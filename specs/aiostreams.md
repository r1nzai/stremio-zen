# AIOStreams

"I want very good integration with aiostreams." This is the feature that most sets the app apart, so it gets its own client rather than being one addon among many.

AIOStreams is self-hosted, and its address, user id and password are entered in the app. Checked against AIOStreams 2.39.2 source (`a5dd3b73`).

## Two ways in

1. **As a normal addon**, through stremio-core, from its manifest link. Gives catalogs, metadata, subtitles and basic streams, with no special code. *Confirmed.*
2. **Its own HTTP API**, called directly. Core's `Stream` keeps only the standard fields, so AIOStreams' parsed details are lost on the way through core. *Confirmed.* Everything below uses this.

Both are used: the addon for catalogs, metadata and subtitles, the API for streams.

## Search API

`GET {base}/api/v1/search?type={movie|series}&id={id}` with `Authorization: Basic base64(uuid:password)`.

- `id` is `tt0111161` for a film, `tt0903747:1:1` for an episode; TMDB and other ids work as in the addon.
- Results come filtered and sorted by the user's own AIOStreams configuration. **Never re-sort them**; local filters only hide.
- The envelope is `{ success, detail, data, error }`; `data` is `{ results, filtered, errors[], statistics[] }`. Failures come as HTTP errors with the same envelope and `error.code`.

Traps, all *confirmed* in `routes/api/search.ts` and `transformers/api.ts`:

- `requiredFields` doesn't choose what comes back; it **drops results** that lack those fields. We don't send it.
- `format` is coerced from text, so `format=false` means **true**. Leave it out unless wanted.
- Nearly every field can be null, and `parsedFile` can be missing. Unknown fields will appear with new versions. The client accepts all of that.
- The user id may be a configuration alias elsewhere in the API, but search looks the id up as given: use the real user id.

### Fields used

| Field | Used for |
| --- | --- |
| `url` | Play it. Without a `url` a result isn't playable here |
| `infoHash`, `nzbUrl`, `externalUrl`, `ytId` | Say why a result can't be played (torrent only, and so on) |
| `requestHeaders`, `responseHeaders` | Request headers go to mpv |
| `cached`, `service`, `library`, `proxied` | Cached mark, service name |
| `size`, `bitrate`, `duration`, `filename`, `folderName` | The row's numbers and tooltip |
| `seeders`, `age`, `indexer`, `addon` | Secondary line |
| `bingeGroup` | Same release for the next episode |
| `subtitles` | Extra subtitle tracks |
| `seadex`, `seadexBest` | Anime mark |
| `parsedFile.resolution, quality, encode, visualTags, audioTags, audioChannels, languages, releaseGroup` | Badges |
| `parsedFile.audioTracks, subtitleTracks` | Track choice before playback: `lang, codec, title, channels, default, forced, commentary, original, hearingImpaired` |
| `message` | Shown as is |

## Features

| # | Feature | Endpoint | Auth | Phase | Source check |
| --- | --- | --- | --- | --- | --- |
| A1 | Rich stream list | `GET /api/v1/search` | Basic | 4 | Confirmed |
| A2 | Your ranking kept, quick filters on top (cached, 4K, HDR, language) | same | Basic | 4 | Confirmed |
| A3 | **Play best**: the first playable result, cached first | same | Basic | 4 | Fields confirmed; the rule is ours, below |
| A4 | Next episode on the same release | same, `bingeGroup` | Basic | 5 | Confirmed. Absent when auto-play is off in AIOStreams |
| A5 | Header-locked and proxied links play | same, `requestHeaders` | Basic | 4 | Confirmed fields |
| A6 | Audio and subtitle language chosen before playback | same, `parsedFile.*Tracks` | Basic | 5 | Fields confirmed; filled only when AIOStreams has probed the file: inferred |
| A7 | AIOStreams' own errors as an Alert, statistics as a footer | same, `errors`, `statistics` | Basic | 4 | Confirmed |
| A8 | Subtitles from its subtitle addons | addon route, through core | in the link | 3 | Confirmed |
| A9 | Its catalogs and metadata on Board and Discover | addon route, through core | in the link | 3 | Confirmed |
| A10 | Rating posters | `GET /api/v1/posters/{service}` | poster key | 7, done | Confirmed: it answers with a redirect to the picture |
| A11 | "AIOStreams is down" banner | `GET /api/v1/health`, `/api/v1/status` | none | 4 | Confirmed |
| A12 | See the configuration, change a few switches | `GET`, `PUT /api/v1/user` | Basic, raw password only | 7, done | Confirmed: there are no partial writes, the whole configuration goes back |
| A13 | Anime ids across Kitsu, MAL, AniList, IMDb | `GET /api/v1/anime` | none seen | 7, done for Trakt | Route, answer and offsets confirmed in its source |
| A14 | Now streaming, history, block this release | `/api/v1/dashboard/streams`, `/blocklist` | admin | Not built, [below](#settings-and-posters) | Routes confirmed, behind `requireAdmin` |
| A15 | Set up from the installed addon: user id and encrypted password are in its link | none | | 1, done | Confirmed: the API accepts the encrypted form. The raw password, needed only for A10 and A12, is asked for once and kept in `aiostreams.key`, encrypted for the Windows account |

**Play best.** Go through results in AIOStreams' order. Take the first that has a `url` and is cached. If none is cached, take the first with a `url` whose addon doesn't say. One that isn't cached is never taken ([below](#what-isnt-cached)). The user's own sort already carries their taste, so we add no scoring. Show what was picked ("4K, Dolby Vision, 18.2 GB"), with Change beside it.

**What was chosen comes before Best.** Rinzai, 2026-12-24: "it doesnt seem to remember which debrid i chose". Until 0.12.1 Play and Resume took the best one each time, whatever had been picked from the list. Now, in this order (`aiostreams/src/pick.rs`, `app/src/title.rs`):

1. **A release picked from the list** counts for that film, or for all of that series, until another is picked. Play, Resume, Continue watching, the menus and the next episode all take it.
2. **What Play took by itself** counts only while that film or episode is halfway, so that it goes on in the same file. For the next one it's Best again: something better may have come.
3. **Best**, as above.

It's known again by what stays when the links change: the file's name; then the binge group, or the release group in the same quality; always with the same debrid service and resolution. A binge group alone isn't enough: what's in it is up to AIOStreams' settings, and it can be as little as a place in the list (*confirmed* in its `generateBingeGroup`). If it's gone, the **nearest** is taken: the same service and resolution, and then as much else in common as there is (group, quality, languages, HDR, addon). If there's nothing with that service and resolution either, Best. Both are said beside the button before it's pressed, and in a toast.

What isn't cached any more isn't taken, and the nearest that's cached is. Where the addon doesn't say, the very file that was picked still wins.

In the list it's marked **Last used** and stands first. *Forget the release I chose* is in every release's menu. Kept on this machine, without links: 400 titles, the oldest go first.

**When it fails.** If the picked link doesn't open, offer the next playable result by name. Move on without asking only when nothing has played yet, and at most twice.

### What isn't cached

Rinzai, 2026-12-25: "if something is not cached,dont start playing it, lets do a start caching button that can trigger the debrid service without counting as something playing". Since 0.17.0.

**It never plays.** Not by Play, Resume, a card, the next episode or the release remembered, and its row can't be pressed. It has a **Start caching** button in the place of the mark, and in its menu. If nothing else is there, the page says so beside a Play that's off.

**Start caching** (`aiostreams/src/cache.rs`, `app/src/caching.rs`) opens the release's own link as a player would, and reads only where it leads. No film is taken, and nothing of it reaches the library, Continue watching, Trakt, the addons' play events or the release that's remembered.

- *Confirmed* in AIOStreams' source (`routes/api/debrid.ts`, `utils/static-errors.ts`): its playback link has the service add the release, waits for up to two minutes if it's set to, and then leads to the film, or to a short notice that says by its file name what happened: `downloading`, `store_limit_exceeded`, `payment_required`, `429`, and so on. A refusal's reason is shown in words.
- Its link also names other releases to try instead, and it would start or play one of those. The app takes them out of the link (`-` in their place, which is AIOStreams' own way to say none).
- Torrentio and others lead to such notices too (`downloading_v2`, `limits_exceeded_v1`, `failed_access_v2`): their names are *inferred*. What isn't understood is said as "its addon didn't say whether the caching has started".

**When it's there.** The app looks after 1, 2, 4, 8, 15 and 30 minutes and then each hour for a day. For a torrent it opens the link again: the service answers for itself, and one that's there already isn't added twice (*confirmed* in `debrid/stremthru.ts`: the same call for each play). For usenet, where that would add it twice, and for other addons, it asks for the title's releases again. AIOStreams' own search wouldn't do for torrents: it keeps what the service said for half an hour, a no as well. Refused three times in a row, it's given up with the reason. The row turns to **Cached** where it stands and a toast says so, never over a film. *How far it is* can't be known this way: only the debrid service's own API says it, and that needs its key here. What was asked for is forgotten when the app closes; the service goes on, and the next look at the title has the answer.

**Which say whether they're cached.** AIOStreams for everything that goes through a debrid or usenet service. It says nothing for what doesn't: direct and HTTP sources, live ones, and addons whose text it can't tell it from. Other addons say it by the common marks (`[RD+]`, `[TB download]`, a lightning bolt, an hourglass). What says nothing plays as before.

**A notice instead of the film.** What's said to be cached may no longer be. Then a notice of some seconds comes, and used to be played to its end and count as watched. The player tells it by its size now (under a twentieth of what the release should have, and under three minutes), stops, and says so.

**Checks** (Linux at 2560 x 1440 and 900 x 700, the Windows build under Wine; made-up AIOStreams, 2026-12-25)
- [x] Started, refused and failed, each with its words; the row follows, and the toast comes about a minute later.
- [x] Resume from Board, and the next episode at the end of one, with nothing cached: neither plays, and the page shows the releases.
- [x] Nothing was sent to Stremio or Trakt meanwhile.
- [ ] *PC:* with TorBox and the real AIOStreams, and with Torrentio's own link.

## Settings and posters

Built in 0.15.0. In code: `aiostreams/src/config.rs`, `app/src/sources.rs`; `art.rs` for the posters.

**Settings, AIOStreams** changes what's set up at AIOStreams itself, so it counts for every device that uses it, the official app too. The page says so.

- **Its password** is asked for once: the link of the addon has an encrypted form only, which `GET` and `PUT /api/v1/user` refuse (*confirmed* in its source). It's kept encrypted, and *Forget the password* deletes it.
- **What can be changed**: each source (the addons inside AIOStreams) on or off, each debrid service on or off, only cached results, and which resolutions to leave out. Everything else is on AIOStreams' own page, a button away.
- **Nothing is sent until Save**, and Undo takes it all back. Saving reads the configuration again first, changes only what was switched, and sends the whole back: another change made meanwhile stays, and so does what this app doesn't know.
- AIOStreams checks every source when it's saved, which can take a while, and refuses all of it if one doesn't answer. What it says is shown, and the switches stay as they were set.
- After a save, the results kept for 10 minutes are thrown away.
- A server that asks for an access key may refuse to save: `GET` doesn't give the key back (*confirmed*), so it can't be sent. *Inferred that this matters only to servers with one.*

**Ratings on every poster** uses the poster service that's set up at AIOStreams (RPDB and its like), with its key, through AIOStreams. It's off at first, counts for this PC, and needs an IMDb id: a title without one, or one the service doesn't have, shows its own poster.

**Not built: A14**, now streaming, history and the blocklist. They're behind AIOStreams' admin sign-in, which only the one who runs the server has. If Rinzai runs it, they can be.

**Checks** (Linux, made-up AIOStreams, 2026-12-24):
- [x] A wrong password says so. The right one is asked for once, also after a restart.
- [x] A source turned off is gone from the next releases; a refused save says why and changes nothing.
- [x] What isn't known here comes back untouched. *`config.rs`, `tests/search.rs`.*
- [x] Rated posters show, and the plain ones where there's none.
- [ ] *PC:* all of it with the real AIOStreams.

## What AIOStreams doesn't offer

- No token or OAuth for apps, only the user id and password. (Its remembered-session cookie serves the configuration API, not search.) *Confirmed.*
- No live updates for clients; those are on admin routes. *Confirmed.*
- No scrobbling or history for clients; its watch state is on only through its Jellyfin bridge. *Confirmed.*
- No recommendations or watchlist. *Confirmed absent from the API routes.*

AIOStreams is AGPL-3.0. Calling its HTTP API doesn't bring that licence here; copying its code would.
