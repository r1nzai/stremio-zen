#!/usr/bin/env python3
"""Writes the licences of all that's in the Windows app and its setup.

    python3 tools/licences.py FILE

The Rust packages are those that end up in the Windows build, with the licence files that each
comes with. The rest is named here by hand: keep it true.
"""

import json
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-gnu"
TEXTS = ("license", "licence", "copying", "copyright", "notice", "unlicense")

HEAD = """Stremio Zen is made by r1nzai: https://github.com/r1nzai/stremio-zen
It isn't made or endorsed by Stremio. It talks to Stremio's service through Stremio's own
open source library, stremio-core.

It comes with these parts, each under its own licence.


libmpv-2.dll: mpv 0.41.0 (v0.41.0-524-g5921fe50b), with FFmpeg and other libraries inside
------------------------------------------------------------------------------------------
Plays the films. It is the file that Stremio's own Windows app comes with, unchanged, from
https://github.com/Stremio/stremio-shell-ng (libmpv-2_x64.zip). It was built with
mpv-winbuild-cmake, and as built is under the GNU General Public License, version 3. Stremio Zen
loads it as a separate file while it runs; another build of libmpv can take its place.

Source:  https://github.com/mpv-player/mpv/tree/5921fe50b
         https://github.com/shinchiro/mpv-winbuild-cmake (how it's built, and from what)
         https://ffmpeg.org
Licence: the GNU General Public License, version 3, at the end of this file


NSIS
----
The setup and the uninstaller are made with NSIS, https://nsis.sourceforge.io, under the zlib
licence.


Rust packages
-------------
"""


def main():
    def cargo(*args):
        return subprocess.check_output(["cargo", *args], cwd=ROOT, text=True)

    tree = cargo("tree", "--locked", "-p", "stremio-zen", "--target", TARGET, "-e", "normal", "--prefix",
                 "none", "-f", "{p}")
    used = {tuple(line.split(" ")[:2]) for line in tree.splitlines() if line}
    known = json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]
    own = {"stremio-zen", "aiostreams", "bridge", "player", "subtitles", "trakt"}
    texts = defaultdict(list)
    bare = []
    for package in sorted(known, key=lambda p: (p["name"], p["version"])):
        if (package["name"], "v" + package["version"]) not in used or package["name"] in own:
            continue
        name = f'{package["name"]} {package["version"]}'
        folder = Path(package["manifest_path"]).parent
        found = files(folder)
        # A package of a workspace may leave them at its top.
        if not found and package["source"] and package["source"].startswith("git+"):
            found = files(folder.parent) or files(folder.parent.parent)
        said = package["license"] or "see its text"
        if not found:
            bare.append(f"{name} ({said})  {package['repository'] or ''}")
        for text in found:
            texts[text].append(f"{name} ({said})")
    out = [HEAD]
    if bare:
        out.append("These name their licence and come without its text:\n\n  " + "\n  ".join(bare) + "\n")
    for text, names in sorted(texts.items(), key=lambda each: each[1][0].lower()):
        out.append("\n" + "=" * 90 + "\n" + "\n".join(names) + "\n" + "-" * 90 + "\n\n" + text + "\n")
    gpl = Path("/usr/share/common-licenses/GPL-3").read_text()
    out.append("\n" + "=" * 90 + "\nlibmpv-2.dll\n" + "-" * 90 + "\n\n" + gpl)
    Path(sys.argv[1]).write_text("".join(out), encoding="utf-8", newline="\r\n")
    print(f"{len(used)} packages, {len(texts)} texts, {len(bare)} without one")


def files(folder):
    found = []
    for file in sorted(folder.iterdir()):
        if file.is_file() and file.name.lower().startswith(TEXTS):
            found.append(file.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip())
    return found


if __name__ == "__main__":
    main()
