# Working on Stremio Zen

Read [specs/PROGRESS.md](specs/PROGRESS.md) first: it says what is done, what is next and what nobody has verified yet. Then read the spec for the part you're changing (listed in [specs/README.md](specs/README.md)).

Rules:

- **The bar.** It must look and work better than the current official Stremio app. Every phase is judged against [specs/00-bar.md](specs/00-bar.md).
- **Keep PROGRESS.md current** in the same commit as the change it describes. Mark a thing done only when it was seen working, and say where (Linux, Windows cross-check, or the PC).
- **Bump the version** in the root `Cargo.toml` for every feature or bug fix.
- **Use Zen's components as they come.** No corner, padding, border or color of our own over them. What Zen has a component for isn't drawn by hand. The few exceptions, each with its reason, are in [specs/design.md](specs/design.md#zens-look).
- **Zen is a general-use library.** App-specific parts live here, never in Zen. If Zen lacks something general, list it under "Zen gaps" in PROGRESS.md and tell the owner; don't change Zen from here.
- **Pin GPUI to the rev Zen pins.** Another rev is another library. Move the two together.
- **Stremio's official repos only** as references (github.com/Stremio). Use upstream stremio-core, no fork. stremio-native is not a reference.
- **This repo is public.** No credentials, tokens, private server addresses or personal details, in code, tests, specs or commit messages. The app asks for them at run time. Nothing the owner says is quoted, in specs, comments or commit messages: write down what it asks for, in plain words and without a name.
- **Don't copy GPL code** (stremio-web, stremio-shell, stremio-shell-ng, stremio-service). Read them for behaviour, write our own. MIT code (stremio-core, stremio-core-web, stremio-video) may be adapted with its notice.
- **Review before `main`.** Every version's changes are read through by [specs/review.md](specs/review.md), and what's found is fixed in commits apart from the features.
- **`main` is what the PC updates from.** Only finished, tested versions go there, by fast-forward ([specs/updates.md](specs/updates.md)). Work on another branch.
- **No CI, no releases.** Builds are made by hand: on the PC, or as a setup with `tools/make-setup.sh` ([specs/installer.md](specs/installer.md)). A setup goes to the owner alone; publishing one needs their word.
- Mark claims in the specs *confirmed* (seen in source or in a test, with where) or *inferred*.
