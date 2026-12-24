# Trakt

"trakt should work as well." The Trakt part is our own small module. Core's Trakt support covers too little.

## What core gives

| Feature | In core | Mark |
| --- | --- | --- |
| Sign-in | A page on Stremio's site links Trakt to the Stremio account; `LogoutTrakt` undoes it | Confirmed |
| Scrobbling | The player model emits `TraktPlaying` and `TraktPaused`; the official app forwards them as analytics and Stremio's servers scrobble | Events confirmed; the server's part inferred |
| Stremio's Trakt addon | `InstallTraktAddon` | Confirmed; which catalogs it serves is inferred |
| Watchlist, ratings, history, Up Next, recommendations | Not there | Confirmed |

## What we build

Against Trakt's public API. Everything about its behaviour is *inferred from its documentation* until tested with a real account.

| # | Feature | How |
| --- | --- | --- |
| T1 | Sign-in | Device code: the app shows a code, Rinzai enters it on Trakt's site. Needs a Trakt API app registered by Rinzai; its id and secret are entered at run time, never committed |
| T2 | Scrobble | start, pause and stop from the player. Stop at 80% or more marks it watched |
| T3 | Up Next row | Watched shows' progress, next unwatched episode first |
| T4 | Recommended row | Personal recommendations, films and shows, from watch history. Trending when there's no history |
| T5 | Watchlist row, add and remove | From Details and the poster menu |
| T6 | Resume | Trakt's playback progress. Compare with Stremio's library and take the newest |
| T7 | Rate, mark watched | From Details and the end of playback |

Every row plays through AIOStreams in one tap.

Rules:

- **Never scrobble twice.** Core's `TraktPlaying` and `TraktPaused` events are dropped. If Trakt is also linked in the Stremio account, say so, since other Stremio apps will scrobble by themselves.
- **Addons can scrobble too.** Core tells installed addons that ask for the `player` resource when something starts, pauses and stops. Without our own Trakt that's as good as in the official app, and it's sent. Once ours is connected it's held back, in `DesktopEnv`, or a Trakt addon and we would both scrobble. *Which addons ask for it is still to be seen on Rinzai's account.*
- **No analytics to Stremio.**
- Scrobbles that fail are queued on disk and sent later, in order.
- Trakt items map to IMDb ids, which core and AIOStreams use; anime falls back to AIOStreams' anime mapping.
- Stay inside Trakt's rate limits: cache rows for 30 minutes, back off when it says so.

Core's library stays the source for local resume and for syncing with the phone and TV Stremio apps, so both are written.
