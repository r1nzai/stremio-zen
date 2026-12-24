# Addons

"I want existing plugins to be compatible with our version."

stremio-core implements the client side of the addon protocol, and it's the same code the official apps run: manifests, and `catalog`, `meta`, `stream`, `subtitles` and `addon_catalog` over HTTP. So existing addons work unchanged. *Confirmed in source.* We add no protocol code of our own.

- The account's addon list is pulled from Stremio (`PullAddonsFromAPI`) and changes are pushed back, so the other Stremio apps stay in step.
- **Installing**: paste a manifest link, or open a `stremio://` link. Show the manifest first: name, what it provides, where it's hosted. Then install.
- **Configuring**: addons that say they're configurable open their configure page in the browser.
- **Removing**: with a confirm dialog. Protected addons can't be removed; core enforces it.
- **Order**: as in the account.
- Manifest links can hold credentials. Never show the whole link by default or log it.

Kinds of stream (core's `StreamSource`):

| Source | Here |
| --- | --- |
| `Url` | Plays |
| `Torrent`, `Rar`, `Zip` | Greyed out with "Needs a torrent engine". Only a P2P addon outside AIOStreams would return one |
| `YouTube` | Opens in the browser |
| `External` | Opens in the browser after a click |
| `PlayerFrame` | Not supported, greyed out |

Checks: the official addon collection loads; the addons in the account all load their manifests; a catalog, a meta, a stream and a subtitle response each come through one third-party addon.
