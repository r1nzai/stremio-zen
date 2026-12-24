# Progress

**Phase 1, the spike.** Version 0.0.0. Last updated 2026-12-24.

## Done

- Specs written.

## Next

1. Cargo workspace on the pinned Zen and GPUI.
2. `aiostreams` crate with tests against recorded shapes.
3. `bridge` crate: DesktopEnv, model, runtime.
4. `player` crate and the two windows.
5. `app`: sign-in, Board, AIOStreams search page.
6. WINDOWS.md, then Rinzai tries it on the PC.

## Unverified

- stremio-core 0.72.0 compiles for Linux with `env-future-send` on Rust 1.100 (confirmed). Running it natively is untested.
- Everything marked *inferred* or *PC* in the specs.

## Zen gaps

General parts the app needs that Zen for GPUI v0.57.0 doesn't export:

- A remote image with a disk cache, a placeholder and a fallback (the Compose library has one).

ConfirmDialog, missing at 0.30.1, is there now.

## Changes since the feasibility study

- Zen went from 0.30.1 to 0.57.0, and its GPUI pin from `fc82fa25` to `a5c5dc39`.
- stremio-core went to 0.72.0, which keeps a new optional `badges` list on streams. AIOStreams' own parsed data is still dropped, and AIOStreams doesn't send badges.
- stremio-shell-ng now has a GPL-3.0 licence.
- AIOStreams' `requiredFields` drops results; the study described it as choosing fields.
