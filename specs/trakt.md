# Trakt

"trakt should work as well." There are two ways to it, and what's watched goes to Trakt by one of them, once:

1. **Through the Stremio account**, since 0.16.0. Trakt linked to the account is all it takes, and nothing is set up here. Rinzai, 2026-12-24: "but trakt is already integrated into my stremio account".
2. **With an own Trakt app**, since 0.14.0, optional: our own small module, `crates/trakt` and `crates/app/src/trakt`. It does what the link can't.

## Through the Stremio account

**How the official app does it** (*confirmed* in stremio-core and stremio-web): the user's record says `trakt` with a date and how long it's good for. The player model emits `PlayerPlaying` at the start, `TraktPlaying` when it goes on and `TraktPaused` when it stops, and the app sends them to Stremio with everything else it reports there. Stremio's servers tell Trakt (*inferred*: their code isn't public). No app holds a Trakt token.

**Here** (`bridge/src/trakt_link.rs`):
- Those three events alone are sent, and only while Trakt is linked and nothing else tells it. None of the others the official app reports. *Seen with a made-up Stremio:* start, pause, going on, a seek and closing the app, in that order, and nothing more; nothing at all with an expired link or without one.
- As in the official app, they say which app it is: ours is `stremio-zen`.
- If Stremio can't be reached they're kept for as long as the app runs and sent in order, tried every 30 seconds. Closing the app waits a moment for the last one.
- The link runs out, as Trakt's permission does. Settings, Trakt says so then, with a button to Stremio's own page for it. Coming back from there the account is read again.
- *Rows on Board* are those of Stremio's own Trakt addon, which one button installs.

| | Link in the Stremio account | Own Trakt app |
| --- | --- | --- |
| What's watched goes to Trakt | Yes | Yes |
| History, watchlist, recommendations on Board | As the Trakt addon has them | Yes, and next episodes inside Continue watching |
| Goes on where another app left off | Between Stremio's own apps, by its library | Any app that tells Trakt |
| Rate, watchlist, mark watched from here | No | Yes |
| Watched without a connection | Until the app is closed | Sent later, also after a restart |

**Never twice**: with an own Trakt connected, Stremio isn't told. The Trakt addon only has lists; one that asks to be told what plays is told only while nothing else does it.

*For the PC, with the real account:* that a film watched here is in Trakt's history once, through the link alone.

# With an own Trakt app

## What core gives

| Feature | In core | Mark |
| --- | --- | --- |
| Sign-in | A page on Stremio's site links Trakt to the Stremio account; `LogoutTrakt` undoes it | Confirmed |
| Scrobbling | As [above](#through-the-stremio-account) | Events confirmed; the server's part inferred |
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
- **Marks made by hand** go there since 0.17.0 as what they are: a season or a series in one message, with only the episodes Trakt doesn't have as watched yet, so nothing is there twice. *Mark as unwatched* takes them out of the history, every play of them and for good, as Trakt has no other way to say it. It's sent once Undo is over, and for an episode at once. Before 0.17.0 it wasn't sent, and Trakt still had them as watched. Through the link in the Stremio account neither is possible, in the official app either.
- **Never lost.** What was watched while Trakt couldn't be reached goes there later, with the time it was watched. A position isn't sent later: a newer one may be there.
- **Addons for Trakt aren't told** what's watched while ours is connected, or it would be there twice: those whose id, name or link has "trakt" in it (`tell_trakt_addons`). Others that ask for the `player` resource still are. Core's events for the link in the Stremio account aren't sent then either.
- **No analytics to Stremio**, but for the three events above, without an own Trakt.
- **One change a second, 500 questions in 5 minutes** are Trakt's limits. Changes go one by one; when it says to wait, that's done, up to 30 seconds. Its lists are asked for at the start, after watching something, and when the window is looked at again after 5 minutes, and only if `last_activities` says something changed. Recommendations every 6 hours.
- **Nothing on Board waits for it.** The lists are on disk and there from the first frame.
- **IMDb ids** are what it's told by, as core and AIOStreams use. For anime from Kitsu, MAL, AniList and AniDB AIOStreams is asked what IMDb calls it (`GET /api/v1/anime`; seasons and offsets as its own source counts them, *confirmed* there). If nobody knows, Trakt isn't told.

## Which place is newer

Both are told what's watched here, a moment apart, so Trakt's counts as news only when it's more than 2 minutes newer *and* somewhere else (another episode, or 2% away). Then:

- Continue watching shows it at Trakt's place, by when it was watched. Titles only Trakt has come in the same way, 20 at most.
- Its page opens on that episode, and starts there. Trakt knows a share and not a second, so mpv is told a share.
- Something watched to its end here since isn't brought back.

One row and not two, because "Continue watching" and "Up next" would mostly hold the same titles. A cross on a card that only Trakt has hides it here until it's watched again; Trakt isn't told.

A series' page ticks the episodes Trakt has as watched too.

Core's library stays the source for local resume and for syncing with the phone and TV Stremio apps, so both are written.

## Checks

With a made-up Trakt (`tools/demo.py`, and the crate's own tests), on Linux and with the Windows build under Wine, 2026-12-24:

- [x] Signing in and cancelling it, disconnecting; tokens changed once when three ask at the same time. Under Wine they're encrypted, and still good after a restart.
- [x] Start, pause, going on and stop, also when the app is closed while playing.
- [x] Trakt out of reach at the end of a film: kept over two starts, and in the history once.
- [x] Resuming at 43% of an episode begun elsewhere. Next episodes, watchlist, ratings, recommendations.
- [ ] *PC, with a real account:* all of [phase 6](phases.md)'s. Above all that the shapes of `up_next` and `recommendations` are as read here.

Not there: watched marks on posters from Trakt's history, and lists other than the watchlist.
