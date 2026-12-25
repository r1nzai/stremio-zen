# When the window is closed

An icon beside Windows' clock stays, tells of new episodes, and opens the app again. And the app opens Stremio's links, once that's asked for. Both since 0.19.0, both in Settings under **This PC**.

## A process of its own

Closing the window ends the app as before. Then, if that's wanted, it starts itself once more as `stremio-zen.exe --tray`: core, the network and an icon, with no window, no GPUI, no pictures and no mpv (`tray.rs`). The official app hides its window and keeps everything (*confirmed*: `OnWindowClose` in stremio-shell-ng), web page and server included. Memory was a complaint about it, so nothing that only a window needs is kept.

| | |
| --- | --- |
| Memory, on Linux, the same build | 26 MB in all, 3 MB of it its own data. The app with its window on Board: 130 MB of its own |
| Asks | Stremio once an hour for the library; the addons every six hours for what's out, which is core's own pace |

**Stay beside the clock** turns it off: closing the window then ends everything. It's on to begin with. The first time, a notice beside the clock says where the app went and how to quit. **Quit** is in the icon's menu, and in the account menu while the window is open.

- A click on the icon, or on what it told, starts the app. The icon goes first and lets go of the data (`running`, [installer.md](installer.md#the-apps-side)), so the two are never on the same files.
- Starting the app any other way asks the icon to make way. It's gone within a moment.
- **New episodes**: core knows which came out since a series was last watched, and which series aren't to be told of (*Notices* in a series' menu). What was out when the window closed isn't told again (`alerts.rs`). One notice for all of them: the series and the episode, or how many and of which. With a PIN on the profile it names nothing.
- After the PC has slept it waits a minute for the network. Core counts a failed question as asked, and would be silent for six hours.
- The icon comes back when Explorer restarts.
- It isn't there after Windows starts, until the app was opened once. Starting with Windows wasn't asked for.

## Updates

- An update that's being built goes on when the window is closed: the window's copy ends its build, and the icon's goes on from what's built. The same the other way round (`updating` in the data folder passes it on, once).
- When it's done the icon starts itself anew from the new file. The app that's opened next is the new one. If it fails, it says so.
- With the switch off, closing ends the build, as before.
- The setup and the uninstaller close the icon, as they do the app ([installer.md](installer.md)).

## Stremio's links

Links that begin with `stremio:`: a title's page, a search, a catalog, one of the app's pages, or an addon. A browser hands them to whichever app Windows names.

- **Never by itself.** *Open them here* in Settings lists the app with Windows. If no other app has the links they open here from then on. If another one has them, that one's entry stays as it is, and Windows' own page opens to choose.
- **Stop** takes away everything that was written, and nothing else. So does the uninstaller, for the copy it uninstalls.
- What's written, all for the user alone (`links.rs`): `Software\Classes\StremioZen.Link`, `Software\Stremio Zen\Capabilities`, a line in `Software\RegisteredApplications`, and `Software\Classes\stremio` only if nobody else has it.
- **A link comes from anywhere**, a web page included. It opens a page and changes nothing: an addon in it is shown with what it brings, and is installed by a press like any other. Only `stremio:` links are taken, never a file or a video.
- With the app open the link goes to it (`door.rs`: a window that's never seen, which hears `WM_COPYDATA`), and what plays goes to its corner. While it's asked who's watching, the link waits.
- Not taken: magnet links and torrent files, which the official app opens. There are no torrents here.

## Checked

With the Windows build under Wine, on made-up data, 2026-12-25: closing to the icon; its click, menu and Quit; the first notice; three new episodes in one notice; the app started beside it, with and without a link; links to the running app; the switch off; an update that's begun in the window, goes on in the icon and ends there, and one that goes on in the window that's opened meanwhile; the links taken, given back, and with another app's entry there, which stays. *PC:* how Windows shows the notices and names the app, the icon on a scaled screen, Windows' page for choosing the app, a link from a real browser, sleep.
