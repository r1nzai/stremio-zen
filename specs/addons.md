# Addons

Existing addons work in this app too.

stremio-core implements the client side of the addon protocol, and it's the same code the official apps run: manifests, and `catalog`, `meta`, `stream`, `subtitles` and `addon_catalog` over HTTP. So existing addons work unchanged. *Confirmed in source.* We add no protocol code of our own.

- The account's addon list is pulled from Stremio (`PullAddonsFromAPI`) and changes are pushed back, so the other Stremio apps stay in step.
- **The page** (0.13.0, laid out anew in 0.16.0; from the menu at the right): what's installed comes first, as cards over the window's whole width: two across at 900 px, four at 2560. Each has its logo or an icon for what it brings, its name, that in words (*Catalogs · Streams*), what it says of itself, its version and host. The one button that stands out is *Configure*, where an addon has something to configure. Beside *Installed* are the lists that installed addons have, each name once however many addons bring it: two of them bring Stremio's *Official* and *Community* (Cinemeta does, *confirmed* in its manifest). How fast each answers is on Speed.
- **Local Files isn't there.** The notice that it had trouble is of no use to anyone (2026-12-24). It's an addon every account has that only Stremio's own server on the PC can answer (`org.stremio.local`, on this machine), and there is none here. So it's neither asked nor shown, and stays in the account for the official app. Other addons' failures are still named. In 0.16.0 only the pages left it out, and a title still asked it for streams and said it had trouble: the made-up one it was tried with had no streams of films and episodes, and the real one says it has. Since 0.16.1 everything that picks an addon picks from one list without it (`AppModel::there`), a request to it is refused before it goes out, and `bridge/tests/local_files.rs` proves both with the real description.
- **Installing**: from a list, or with *Add by link*: to the manifest, to its setup page, with `stremio://` or without a scheme. A dialog says first what it is, what it brings, for what and from which host. For the same addon with other settings it offers to replace the one that's there; for the same link, an update if the addon has changed since. `stremio://` links in a browser still open the official app: taking them over would be noticed only when they don't work there any more.
- **Configuring**: *Configure* opens the addon's own page in the browser. One that is nothing without it can't be installed until then.
- **Removing**: with a dialog that says it goes from the account, so from all devices. Protected addons (Cinemeta) can't be removed; core enforces it.
- **Order**: as in the account. A new one goes last, also when it replaces another.
- Manifest links can hold credentials. Never show the whole link by default or log it.

Kinds of stream (core's `StreamSource`):

| Source | Here |
| --- | --- |
| `Url` | Plays |
| `Torrent`, `Rar`, `Zip` | Greyed out with "Needs a torrent engine". Only a P2P addon outside AIOStreams would return one |
| `YouTube` | Opens in the browser |
| `External` | Opens in the browser after a click, if it leads to a web page: nothing that would start another program |
| `PlayerFrame` | Not supported, greyed out |

Checks: the official addon collection loads; the addons in the account all load their manifests; a catalog, a meta, a stream and a subtitle response each come through one third-party addon.

## Sharing one

*Copy link* on an addon gives its link (0.18.0), as *Share* does in the official app. An addon that was set up often has one's own keys and passwords in its link, so one that looks like it says that first (`Plugin::link`, `bridge/src/addons.rs`).

## Streams beside AIOStreams

Since 0.13.0 every other addon that has streams is asked too, at the same time.

- **Order.** AIOStreams' results first, in its order. The others' go after them as they come, and nothing that's there moves. *One more addon* says who is still asked.
- **Waiting.** The list shows, and Play works, once AIOStreams has answered with something that plays. If it has nothing, or isn't installed, the first that plays; only if nothing does are all waited for.
- **Play** takes the best as before: the first cached one of the whole list. So AIOStreams' own wins unless it has no cached one. What isn't cached is never taken ([aiostreams.md](aiostreams.md#what-isnt-cached)).
- **What they are** is read from their words, as the protocol has only a name and a description: resolution, source, codec, HDR, sound, languages, size, and by the usual marks whether a debrid service has it (`[RD+]`, a lightning bolt). What isn't understood is shown as the addon says it (`crates/aiostreams/src/plain.rs`; our own rules, none of AIOStreams' code).
- The same link from two addons is listed once.
- An addon that fails is named over the list, and the others show.
- A release of theirs is remembered, resumed and followed to the next episode like any other.

**Checks** (Linux and Wine, with made-up addons and a made-up account, 2026-12-24):
- [x] The lists load, are searched, and scroll with 60 in them.
- [x] By link and from a list: installed, on the account, and its streams show and play.
- [x] Removed: gone from the account; without AIOStreams the others' streams stand alone.
- [ ] *PC:* the official collection, and an addon of one's own such as a debrid library.
