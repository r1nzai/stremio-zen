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
| A10 | Rating posters | `GET /api/v1/posters/{service}` | poster key | 7 | Route confirmed |
| A11 | "AIOStreams is down" banner | `GET /api/v1/health`, `/api/v1/status` | none | 4 | Confirmed |
| A12 | See the configuration, change a few switches | `GET`, `PUT /api/v1/user` | Basic, raw password only | 7 | Routes confirmed; a partial write being safe is inferred, so test on a copy |
| A13 | Anime ids across Kitsu, MAL, AniList, IMDb | `GET /api/v1/anime` | none seen | 7, done for Trakt | Route, answer and offsets confirmed in its source |
| A14 | Now streaming, history, block this release | `/api/v1/dashboard/streams`, `/blocklist` | admin | 7 | Routes confirmed, behind `requireAdmin`; how to sign in as admin is unchecked |
| A15 | Set up from the installed addon: user id and encrypted password are in its link | none | | 1, done | Confirmed: the API accepts the encrypted form. The raw password, needed only for A12, would go in Windows Credential Manager |

**Play best.** Go through results in AIOStreams' order. Take the first that has a `url` and is cached. If none is cached, take the first with a `url` and say it isn't cached. The user's own sort already carries their taste, so we add no scoring. Show what was picked ("4K, Dolby Vision, 18.2 GB"), with Change beside it.

**What was chosen comes before Best.** Rinzai, 2026-12-24: "it doesnt seem to remember which debrid i chose". Until 0.12.1 Play and Resume took the best one each time, whatever had been picked from the list. Now, in this order (`aiostreams/src/pick.rs`, `app/src/title.rs`):

1. **A release picked from the list** counts for that film, or for all of that series, until another is picked. Play, Resume, Continue watching, the menus and the next episode all take it.
2. **What Play took by itself** counts only while that film or episode is halfway, so that it goes on in the same file. For the next one it's Best again: something better may have come.
3. **Best**, as above.

It's known again by what stays when the links change: the file's name; then the binge group, or the release group in the same quality; always with the same debrid service and resolution. A binge group alone isn't enough: what's in it is up to AIOStreams' settings, and it can be as little as a place in the list (*confirmed* in its `generateBingeGroup`). If it's gone, the **nearest** is taken: the same service and resolution, and then as much else in common as there is (group, quality, languages, HDR, addon). If there's nothing with that service and resolution either, Best. Both are said beside the button before it's pressed, and in a toast.

A cached one wins over a nearer one that isn't cached, unless the one that was picked wasn't cached then either: a wait is worse than another release.

In the list it's marked **Last used** and stands first. *Forget the release I chose* is in every release's menu. Kept on this machine, without links: 400 titles, the oldest go first.

**When it fails.** If the picked link doesn't open, offer the next playable result by name. Move on without asking only when nothing has played yet, and at most twice.

## What AIOStreams doesn't offer

- No token or OAuth for apps, only the user id and password. (Its remembered-session cookie serves the configuration API, not search.) *Confirmed.*
- No live updates for clients; those are on admin routes. *Confirmed.*
- No scrobbling or history for clients; its watch state is on only through its Jellyfin bridge. *Confirmed.*
- No recommendations or watchlist. *Confirmed absent from the API routes.*

AIOStreams is AGPL-3.0. Calling its HTTP API doesn't bring that licence here; copying its code would.
