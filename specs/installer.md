# Installer

A setup like that of a finished product, with an icon and all (asked for on 2026-12-24). One file, `StremioZen-VERSION-setup.exe`, handed over by itself: nothing is published on GitHub, and the file isn't in the repo.

## What it does

- **Installs for one user**, without an administrator, in `%LOCALAPPDATA%\Programs\Stremio Zen`: the app, `libmpv-2.dll`, `licences.txt` and the uninstaller. Adds a Start menu entry, and one on the desktop if its box is ticked. Windows 10 or later, 64 bit.
- **Nothing else has to be installed.** libmpv is beside the app, so the official Stremio isn't needed.
- **What a copy run with Cargo knew stays.** Both keep their data in `%LOCALAPPDATA%\stremio-zen`, so the sign-in, settings and pictures carry over. The setup never touches that folder.
- **Installs over an older version.** If the app is open it says so, closes it as its own cross does, which saves the position, and waits up to 10 seconds for it to go. Cancel changes nothing.
- **Installed apps** in Windows shows its name, icon, version, publisher and size. An update from source corrects the version there at its first start (`desktop.rs`).
- **The icon beside the clock** ([tray.md](tray.md)) is closed too, by the setup and by the uninstaller, without a question.
- **Uninstalling** removes what the setup wrote, the shortcuts, and the entries that open Stremio's links with this copy, and asks whether to delete the data too. No is the button that's ready. A file of someone else's in the folder keeps the folder.
- **`/S`** does either without a word, keeps the data and starts nothing. `/D=folder`, last on the line, says where.

## The app's side

- **One copy at a time** for each data folder. A second start brings the first one's window to the front and ends. It's a lock on the file `running`, which Windows lets go of even after a crash.
- **Icon, name, version, publisher and high-DPI manifest** are in the exe (`crates/app/build.rs`). There's no console window in a release build.
- **Update from source works as before** ([updates.md](updates.md)). It needs the checkout, Git, Rust and Visual Studio's C++ tools on the PC; without a checkout the page says so and what to do.

## The icon

A moon over a stream, on Zen's dark glass in its lilac: ours, drawn for this, with nothing of Stremio's in it. `crates/app/assets/icon/icon.svg`, and `icon-small.svg` up to 40 px with fewer, thicker lines. `tools/icon.py` makes the `.ico` with 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 px. Looked at from 16 px on a light and a dark taskbar.

## libmpv

The setup ships `libmpv-2.dll` from `libmpv-2_x64.zip` in Stremio's own [stremio-shell-ng](https://github.com/Stremio/stremio-shell-ng): the file the official app for Windows installs (*confirmed* in its installer script). mpv v0.41.0-524-g5921fe50b, 117,991,936 bytes, SHA-256 `abf3d4b0871a77029183c101343e0de901e07725337243fb4775b44c9e9d7749`. It asks for nothing but Windows' own files (*confirmed* from its imports).

**Its licence is the GPL** (*confirmed* in the build options it reports). `licences.txt` has the text, where it comes from and where its source is. Handing the setup to others would mean the app has to come on terms that fit the GPL, and there's no licence for it yet ([decisions.md](decisions.md), 13). For one's own PC that doesn't come up. Ask before publishing it anywhere.

`licences.txt` also lists every Rust package that's in the app, with its licence and, where its source has it, the text. `tools/licences.py` writes it.

## Making one

On Linux. From a commit that's on `main`, because the app compares the commit it was built from with GitHub's:

```sh
rustup target add x86_64-pc-windows-gnu
# mingw-w64, nsis, librsvg2-bin
GPUI_SHADERS_DIR=shaders tools/make-setup.sh libmpv-2.dll out
```

**The shaders.** GPUI compiles its Windows shaders with Microsoft's compiler, which only runs on Windows. `tools/shaders.c` calls Microsoft's `d3dcompiler_47.dll` under Wine to make the same files, and says how. Without them the build works and no window ever opens.

A build on the PC, with Visual Studio's tools, works too: `cargo build --release`, and the exe as the script's third word.

**Not signed.** Windows shows "Windows protected your PC" the first time: *More info*, then *Run anyway*. A certificate costs money, and a new one gets the same warning until enough people have run it.

## Checked

Under Wine, 2026-12-24, with made-up data:

- The setup by hand and with `/S`: files, Start menu, desktop shortcut, *Open Stremio Zen*, and the entry in Installed apps.
- 0.12.0 over an older one that was open: it asks, closes it, replaces the files, and the app comes back with its data.
- Uninstalling by hand and with `/S`, with the app open too; data kept, and data deleted; a strange file in the folder left alone.
- 0.19.0, 2026-12-25: over 0.18.0; over itself with the icon beside the clock, which it closes; and uninstalling with the icon there, which goes, and with Stremio's links taken, whose entries go too.
- A second start ends at once and leaves the first. The version in Installed apps follows the exe.
- The finished app from its installed place opens on Board in a quarter of a second, opens titles, and plays with the libmpv beside it. *This one had a GPUI changed for Wine*, which lacks Direct Manipulation, DirectComposition and a part of DirectWrite that GPUI uses. The unchanged one says in Wine that its window can't open, and why.
- The exe asks for Windows' own DLLs only, has its version, manifest and icon, and opens no console.

*PC:* everything in [WINDOWS.md](WINDOWS.md) under *The installer*. This is the first build made on Linux that a PC runs: until now it was built there.
