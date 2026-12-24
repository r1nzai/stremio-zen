# Browsing

What each screen does. How it looks is in [design.md](design.md); what it's judged on is in [00-bar.md](00-bar.md). Which core model feeds it is *confirmed* from stremio-web's routes.

| Screen | Core model | Must do |
| --- | --- | --- |
| Board | `continue_watching_preview`, `board` (`CatalogsWithExtra`) | Continue Watching first, then Trakt rows, then catalogs. `LoadRange` for rows in view and ahead. Next page as a row reaches its end |
| Discover | `discover` (`CatalogWithFilters`) | Type, catalog and genre; endless poster grid |
| Details | `meta_details` | Film or series, seasons and episodes, one main button, streams from the AIOStreams API with other addons' after them |
| Search | `search` (`CatalogsWithExtra` with a search extra) | As you type, merged best matches, then by addon |
| Library | `library` (`LibraryWithFilters`) | Type and sort, grid |
| Calendar | `calendar` | Episodes by day. Phase 8 |
| Addons | `installed_addons`, `remote_addons`, `addon_details` | See [addons.md](addons.md) |
| Settings | `ctx.profile.settings` and ours | Accounts, playback, subtitles, appearance |

**Images.** GPUI's `img` can load from a URL but keeps nothing on disk. We add a cache: memory for what's on screen, disk for the rest. Decode off the main thread at the size drawn. Cancel what scrolls away. A failed poster shows the title on a plain card.

**Saved state.** On leaving a screen keep its scroll position, filters and focus, and restore them on return. On exit save a snapshot of Board, so the next start paints it before any request.

**Offline.** Core's storage has the library, so Library and Continue Watching always open. Rows that can't load say so once, with Retry.

**Keyboard.** Arrows move between posters and rows, Enter opens, Space plays, Ctrl+K opens the command palette, `/` searches, Esc or Alt+Left goes back.
