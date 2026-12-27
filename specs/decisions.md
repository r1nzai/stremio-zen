# Decisions

Newest last. Change one by adding a new entry that names the old.

| # | Date | Decision | Why |
| --- | --- | --- | --- |
| 1 | 2026-12-22 | Full Rust, GPUI and Zen | Asked for: all of it in Rust |
| 2 | 2026-12-22 | Official Stremio repos only; upstream stremio-core, no fork | A third party's rebuild isn't something to build on. Core is MIT Rust and is what the official apps run |
| 3 | 2026-12-22 | mpv through libmpv2 for video | Nothing in pure Rust decodes H.264 and HEVC in production, renders ASS subtitles, or handles HDR. ffmpeg would mean rebuilding mpv; Media Foundation is weak on MKV and has no ASS |
| 4 | 2026-12-22 | mpv in its own window under a transparent GPUI window | GPUI on Windows can't show an outside texture or view. Drawing mpv into a texture is the path Stremio left for being 2 to 5 times less efficient |
| 5 | 2026-12-22 | Links only, no torrent engine, no server.js | Every stream comes from AIOStreams, already resolved. Torrent-only results are greyed out |
| 6 | 2026-12-22 | Personal install on one Windows PC | It's for personal use. No installer, updater, signing, other platforms or translations |
| 7 | 2026-12-24 | AIOStreams streams come from its Search API, not through core | Core drops AIOStreams' parsed details |
| 8 | 2026-12-24 | Our own Trakt module; core's Trakt events are ignored | Core has no watchlist, Up Next or recommendations, and its scrobbling sends player analytics to Stremio |
| 9 | 2026-12-24 | GPL code is not copied | The study said licences don't matter for a personal install. This repo is public, and publishing is distributing, so copied GPL code would put the app under the GPL. Replaces that point of the study |
| 10 | 2026-12-24 | The bar: look and work better than the official app | The basic requirement. See 00-bar.md |
| 11 | 2026-12-24 | No CI; built by hand on the PC | Nothing has to be set up or paid for. *Inferred* |
| 12 | 2026-12-24 | Core's storage is one JSON file per key, not SQLite | Core reads and writes whole buckets by key; files are simple to look at and need no C library |
| 13 | 2026-12-24 | No licence file yet | Left open. Without one, others may look but not reuse |
| 14 | 2026-12-24 | libmpv is loaded at run time with our own few declarations, not through the libmpv2 crate | Nothing to download or link to build, the copy the official Stremio installs can be used, and without it the rest still works. Changes how 3 is done |
| 15 | 2026-12-24 | mpv's window lies under the app's own window, which goes see-through | One window for Windows and for whoever uses it: title bar, snapping, fullscreen and Alt+Tab stay GPUI's. Replaces the separate overlay window in 4 |
| 16 | 2026-12-24 | The AIOStreams account is read from the installed addon's link | Nothing to set up. Its API takes the link's encrypted password (confirmed in its source) |
| 17 | 2026-12-24 | Search results on screen keep their place when a slow addon answers | The one about to be clicked mustn't move, even if a better match comes late |
| 18 | 2026-12-24 | It updates from source, on a press | Asked for. Replaces "no updater" in 6. How: [updates.md](updates.md) |
| 19 | 2026-12-24 | Changes that lose something wait 30 seconds before they reach the account | Core can't put a position back, and other devices and Trakt would already have it. See [browse.md](browse.md) |
| 20 | 2026-12-24 | The small player is the same two windows with a hole in the page | The page goes on working behind it, and mpv never restarts. Copying the picture into the page would cost what 4 and 15 save. See [player.md](player.md) |
| 21 | 2026-12-24 | `main` holds finished versions only, and the app updates from it | Asked for. The updater followed the default branch before, which is where work is done, so unfinished work could have reached the PC. See [updates.md](updates.md) |
| 22 | 2026-12-24 | Positions are kept by core's player model, told every 5 seconds, with a copy on disk between its own saves | Asked for before anything else of the player. It's what the official apps use, so watched, finished and next mean the same on every device. Core alone would lose up to 3 minutes in a crash. See [player.md](player.md) |
| 23 | 2026-12-24 | A volume above 100% lasts for one title | Some films are too quiet at 100%. The next title may be loud |
| 24 | 2026-12-24 | Skip intro works only for an account with Stremio premium, with core's times first and the file's chapters after them. No outside intro database | Asked for: only where the account has premium |
| 25 | 2026-12-24 | Another episode is only changed to once there's a release of it, the same group's if it has one | What's on isn't lost to a search that finds nothing, and quality, sound and subtitle timing stay as they were |
| 26 | 2026-12-24 | Auto sync asks Stremio first and otherwise listens to the film, with nothing new to install | mpv can already do the hearing. An addon that syncs elsewhere would be sent what's watched, and Stremio's only knows releases it has seen, for its own addon's files. See [player.md](player.md) |
| 27 | 2026-12-24 | Auto sync moves nothing unless it's sure | A wrong place is worse than a late one: nobody can tell any more what was right |
| 28 | 2026-12-24 | What's picked while watching is kept in our own file, by series and by release | Core keeps it by link, and debrid links change |
| 29 | 2026-12-24 | Skipping without asking is off to begin with, and happens once per episode | Stremio's times are what others skipped, not a fact. A wrong one that nobody asked for would lose a scene |
| 30 | 2026-12-24 | No side bar: places at the left of the title bar, search in the middle, the account and what's seldom opened behind one button at the right | It wasted space, with a bar at the top already |
| 31 | 2026-12-24 | A series is marked watched only when nothing is left of it, unlike the official app | One tick for one episode of forty says nothing. See [design.md](design.md) |
| 32 | 2026-12-24 | Zen's components as they come, with no style of our own over them. Exceptions are listed with their reason in [design.md](design.md#zens-look) | The app is to follow Zen's rules, and looked like something else where it didn't |
| 33 | 2026-12-24 | A setup made with NSIS on Linux, per user, that ships the official app's own libmpv. Handed over as a file, not published | Asked for, as good as a finished product's. Nothing else to install, no administrator, and libmpv is the file the official app already runs. See [installer.md](installer.md) |
| 34 | 2026-12-24 | One running copy for each data folder | Two would write over each other's files, and a double click on a shortcut shouldn't open two |
| 35 | 2026-12-24 | A release picked by hand is taken for the whole film or series from then on, before AIOStreams' best. What Play took by itself counts only while it's halfway | A choice that has to be made again each evening isn't one. See [aiostreams.md](aiostreams.md) |
| 36 | 2026-12-24 | The app opens as it was left, but on Board and without what was typed | Asked for, of the library's tabs first. See [design.md](design.md#whats-remembered) |
| 37 | 2026-12-24 | Other addons' streams go after AIOStreams' as they come, and aren't sorted in among them | Its order is the user's own ranking, and nothing on screen should move. See [addons.md](addons.md) |
| 38 | 2026-12-24 | ~~`stremio://` links aren't taken over from the official app; a pasted one works~~ Changed by 65 | It would change how the PC opens them while both are installed |
| 39 | 2026-12-24 | Addons have a page of their own, apart from the account and from Settings | It's where things are looked for in the official app too, and what's there is long |
| 40 | 2026-12-24 | Trakt's next episodes go into Continue watching, not into a row of their own | The two would mostly hold the same titles, and each title is once on Board's top. See [trakt.md](trakt.md) |
| 41 | 2026-12-24 | Signing in to Trakt with PKCE and the user's own app; its tokens in a file that Windows encrypts | Trakt's new apps have no secret, and Credential Manager is too small. It replaces the device code of the first plan |
| 42 | 2026-12-24 | Marking something as unwatched isn't told to Trakt | It would delete all its plays from the history, and nothing brings them back |
| 43 | 2026-12-24 | AIOStreams' settings: four kinds of switches here, the rest on its own page, and a Save | They're what's changed from one evening to the next. Each save goes to every device and makes AIOStreams check all its sources, so it isn't done with each switch. See [aiostreams.md](aiostreams.md#settings-and-posters) |
| 44 | 2026-12-24 | AIOStreams' admin parts aren't built | They need the server's own admin, which a user of it doesn't have |
| 45 | 2026-12-24 | ~~No notifications of new episodes from a closed app~~ Changed by 64 | It would need a program that always runs. The calendar and the marks say it. See [browse.md](browse.md#calendar) |
| 46 | 2026-12-24 | Picture in picture is a second GPUI window with mpv's own under it | The same code as the app's window, and mpv plays on without knowing. See [player.md](player.md#picture-in-picture) |
| 47 | 2026-12-24 | What's watched reaches Trakt through the link in the Stremio account; an own Trakt app is an extra | A linked account is all there is to set up. Three events go to Stremio for it, and no others. Changes 8, which sent none. See [trakt.md](trakt.md#through-the-stremio-account) |
| 48 | 2026-12-24 | Account, Addons, Settings, Updates and Speed are one place with one layout, over the window's width | They were hard to read, each in a way of its own. Changes 39: Addons is an entry of it. See [design.md](design.md#settings-and-the-like) |
| 49 | 2026-12-24 | The Local Files addon is neither asked nor shown, and stays in the account | Its trouble is of no use to anyone. Only Stremio's server on the PC can answer it, and there is none here |
| 50 | 2026-12-24 | The picture's window no longer owns the app's, and the app keeps the two in order itself | The app didn't show in a dock while it was open. Docks may leave out windows that have an owner. Changes how 15 is done. See [player.md](player.md#as-other-programs-see-it) |
| 51 | 2026-12-24 | Windows gets stills of the film for Alt+Tab, the taskbar and docks | It was an empty window in Alt+Tab. The app's window is see-through while a film plays, so its own small picture is empty |
| 52 | 2026-12-24 | The app's window doesn't animate while something plays | The video changed at once while the rest moved. Two windows can't be animated as one. One window can, and waits for a line in the GPUI fork. See [player.md](player.md#moving-together) |
| 53 | 2026-12-24 | The app updates itself, with a bar and no terminal, and never restarts by itself | Asked for. The script stays for doing it by hand. See [updates.md](updates.md#in-the-app-without-a-terminal) |
| 54 | 2026-12-25 | What isn't cached never plays; a button has the debrid service get it | A notice in the place of a film isn't a film. It opens the release's own link without playing it, so no key is needed here. See [aiostreams.md](aiostreams.md#what-isnt-cached) |
| 55 | 2026-12-25 | A series and a season can be marked as watched, with Undo | Asked for, by episode and by series. See [browse.md](browse.md#right-click) |
| 56 | 2026-12-25 | Marking as unwatched takes it out of Trakt's history, with an own Trakt app | Changes 42: a mark that Trakt puts back isn't one. A season or a series can be undone before it's sent |
| 57 | 2026-12-25 | The player closes at the end when nothing comes next, films too | So that it's seen to be marked as watched. See [player.md](player.md#episodes-and-up-next) |
| 58 | 2026-12-25 | A release is said to be cached or on its way only when the debrid service's own list has it | What addons answer proved nothing: one said it was on its way, and the service never had it. See [aiostreams.md](aiostreams.md#what-isnt-cached) |
| 59 | 2026-12-25 | Cast and crew come from what the title's addon already sends | Asked for. Another service would need a key and would learn what's looked at. See [design.md](design.md#cast-and-crew) |
| 60 | 2026-12-25 | What the official app has and ours hasn't is decided by whoever the app is for, from the list in [00-bar.md](00-bar.md#left-out) | The bar is to be better in everything. Several were left out here before without asking: 38, 45, and what 00-bar.md said wouldn't be matched |
| 61 | 2026-12-25 | The app tells Windows itself what plays | mpv's own way would show mpv's name and know nothing of episodes. See [player.md](player.md#windows-media-panel) |
| 62 | 2026-12-25 | Accounts are made, changed and deleted on Stremio's own pages | They take a password and terms, which belong to Stremio's pages and not to ours |
| 63 | 2026-12-25 | Of the fourteen things left out, profiles, the spotlight, the icon by the clock and `stremio:` links are built. The rest stays out, trailers in the app too | Chosen from the list in [00-bar.md](00-bar.md#left-out) |
| 64 | 2026-12-25 | What stays when the window is closed is a process of its own, without a window | Memory was a complaint about the official app, which keeps everything. See [tray.md](tray.md) |
| 65 | 2026-12-25 | `stremio:` links open here only after a press in Settings, and never take another app's entry | Windows leaves the choice to whoever uses it. A link opens a page and changes nothing |
| 66 | 2026-12-25 | Profiles are the official app's own, and everything this app keeps itself is kept apart for each | A second kind of profile would show different people in the two apps. See [profiles.md](profiles.md) |
| 67 | 2026-12-25 | Every button over a picture stands on a dark backing of the app's own, with Zen's button on it as it comes | They were hard to see on most pictures. See [design.md](design.md#buttons-over-pictures) |
| 68 | 2026-12-26 | mpv blurs the film behind the controls, with a shader of ours | It's the only place that has the film: Zen's blur ends at the app's window, and Windows' own blurs a whole window, stops when it isn't the active one, and has its own look. It works with two windows and will with one |
| 69 | 2026-12-26 | The bar over a film is a pane with a greatest width, in two rows | A strip across a wide screen puts its ends far apart, and glass shows as glass with the film around it |
| 70 | 2026-12-26 | mpv draws in a child window of the app's, and GPUI over it | Windows moves, animates and pictures one window as one. Possible since the GPUI fork's `caabd72`. Replaces 15, 50, 51 and 52, and the code that kept two windows together went with them |
| 71 | 2026-12-27 | Over a film a clearer glass of the app's own, not Zen's | Picked from two drawings. Zen's tint is for a page and left too little of the film. It's in `look.rs`, and Zen stays as it is |
| 72 | 2026-12-27 | mpv fills the black beside a film while the bar is on it, and the app covers the rest | The bar of a wide film lies on black, where nothing shows that it's glass. The film is only in mpv. The other ways had mpv take a wide film for another shape, which puts drawn and styled subtitles in the wrong place, or read its picture back from the graphics card again and again |
