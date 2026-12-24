# Trakt

"trakt should work as well." The Trakt part is our own small module, since 0.14.0: `crates/trakt` talks to Trakt, `crates/app/src/trakt` does the rest. Core's Trakt support covers too little.

## What core gives

| Feature | In core | Mark |
| --- | --- | --- |
| Sign-in | A page on Stremio's site links Trakt to the Stremio account; `LogoutTrakt` undoes it | Confirmed |
| Scrobbling | The player model emits `TraktPlaying` and `TraktPaused`; the official app forwards them as analytics and Stremio's servers scrobble | Events confirmed; the server's part inferred |
| Stremio's Trakt addon | `InstallTraktAddon` | Confirmed; which catalogs it serves is inferred |
| Watchlist, ratings, history, Up Next, recommendations | Not there | Confirmed |

## What we build

Against Trakt's public API, from its [documentation](https://developer.trakt.tv/docs) as it was in December 2026. **No real Trakt has been asked yet**: everything about its behaviour is *inferred* until Rinzai connects an account.

| # | Feature | How | Built |
| --- | --- | --- | --- |
| T1 | Sign-in | In the browser, with an app of Rinzai's own at Trakt. [Below](#signing-in) | 0.14.0 |
| T2 | Scrobble | Start, pause and stop from the player. Past 80% Trakt marks it watched | 0.14.0 |
| T3 | Up Next | The next episode of each series, and what's halfway in other apps, inside Continue watching | 0.14.0 |
| T4 | Recommended | A row of films and one of series; what's trending where there's nothing to recommend from, and called that | 0.14.0 |
| T5 | Watchlist | A row; added and removed from a title's page and a poster's menu | 0.14.0 |
| T6 | Resume | Trakt's place or Stremio's, whichever is newer | 0.14.0 |
| T7 | Rate, mark watched | From a title's page and a poster's menu, and asked once after a film | 0.14.0 |

Every row plays through the streams there are in one tap.

## Signing in

Trakt changed this in the autumn of 2026 (*confirmed* in its documentation): new apps have no client secret, sign people in with PKCE, and a "development" app serves its owner and 16 others, which is all this needs. Making one is free and asks for a GitHub account.

1. Settings, Trakt, leads to Trakt's page for that. The app there gets any name, and the redirect address `http://localhost:47831/trakt`.
2. Its client ID is pasted into Settings. It isn't a secret, but it's the user's own, so it's never in this repository.
3. *Connect* opens Trakt in the browser. The app listens on that port, on this PC alone and only until the answer comes, and takes only the answer to its own question (`state`, and PKCE's proof).

- Tokens last a week and are changed a day before that. Each refresh token works once, so the new ones are written down before they're used.
- They're in `trakt.key`, encrypted for the Windows account (DPAPI). Not in Credential Manager, which holds 2,560 bytes at most: two tokens may be longer.
- *Disconnect* revokes them and forgets all that came from Trakt.
- Trakt deletes apps that nobody used for 30 days. Then it's *Trakt doesn't accept this client ID*, and a new one is made.
- Trakt's terms want this sentence shown, and it is: "Stremio Zen uses Trakt but is not endorsed or certified by Trakt."

## Rules

- **Never twice.** What counts as watched is written to disk first, then sent, then crossed out. If no answer came, the history is asked whether it's there before it's added again, within 15 minutes of that time.
- **Never lost.** What was watched while Trakt couldn't be reached goes there later, with the time it was watched. A position isn't sent later: a newer one may be there.
- **Addons for Trakt aren't told** what's watched while ours is connected, or it would be there twice: those whose id, name or link has "trakt" in it (`tell_trakt_addons`). Others that ask for the `player` resource still are. Core's `TraktPlaying` and `TraktPaused` are dropped as before.
- **No analytics to Stremio.**
- **One change a second, 500 questions in 5 minutes** are Trakt's limits. Changes go one by one; when it says to wait, that's done, up to 30 seconds. Its lists are asked for at the start, after watching something, and when the window is looked at again after 5 minutes, and only if `last_activities` says something changed. Recommendations every 6 hours.
- **Nothing on Board waits for it.** The lists are on disk and there from the first frame.
- **IMDb ids** are what it's told by, as core and AIOStreams use. For anime from Kitsu, MAL, AniList and AniDB AIOStreams is asked what IMDb calls it (`GET /api/v1/anime`; seasons and offsets as its own source counts them, *confirmed* there). If nobody knows, Trakt isn't told.

## Which place is newer

Both are told what's watched here, a moment apart, so Trakt's counts as news only when it's more than 2 minutes newer *and* somewhere else (another episode, or 2% away). Then:

- Continue watching shows it at Trakt's place, by when it was watched. Titles only Trakt has come in the same way, 20 at most.
- Its page opens on that episode, and starts there. Trakt knows a share and not a second, so mpv is told a share.
- Something watched to its end here since isn't brought back.

One row and not two, because "Continue watching" and "Up next" would mostly hold the same titles. A cross on a card that only Trakt has hides it here until it's watched again; Trakt isn't told.

A series' page ticks the episodes Trakt has as watched too. *Mark as unwatched* doesn't reach Trakt: there it would delete every play of it from the history, for good.

Core's library stays the source for local resume and for syncing with the phone and TV Stremio apps, so both are written.

## Checks

With a made-up Trakt (`tools/demo.py`, and the crate's own tests), on Linux and with the Windows build under Wine, 2026-12-24:

- [x] Signing in and cancelling it, disconnecting; tokens changed once when three ask at the same time. Under Wine they're encrypted, and still good after a restart.
- [x] Start, pause, going on and stop, also when the app is closed while playing.
- [x] Trakt out of reach at the end of a film: kept over two starts, and in the history once.
- [x] Resuming at 43% of an episode begun elsewhere. Next episodes, watchlist, ratings, recommendations.
- [ ] *PC, with a real account:* all of [phase 6](phases.md)'s. Above all that the shapes of `up_next` and `recommendations` are as read here.

Not there: watched marks on posters from Trakt's history, and lists other than the watchlist.
