#!/usr/bin/env bash
# Makes StremioZen-VERSION-setup.exe, on Linux. See specs/installer.md for what it needs and why.
#
#   GPUI_SHADERS_DIR=... tools/make-setup.sh LIBMPV_DLL OUT_FOLDER [EXE]
#
# LIBMPV_DLL is libmpv-2.dll from the libmpv-2_x64.zip in Stremio's stremio-shell-ng. Its version
# and licence are in tools/licences.py: keep the two in step. EXE is an app built otherwise, to try
# a setup with; what's handed out is always built here, from a commit.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dll=$(realpath "$1") out=$(realpath "$2") exe=${3:-}
target=x86_64-pc-windows-gnu
cd "$root"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

if [ -z "$exe" ]; then
    # The app compares the commit it's built from with GitHub's main.
    if [ -n "$(git status --porcelain)" ]; then
        echo "Commit first: the app has to know what it was built from." >&2
        exit 1
    fi
    : "${GPUI_SHADERS_DIR:?names the folder of compiled shaders (tools/shaders.c makes them)}"
    cargo build --locked --release -p stremio-zen --target $target
    folder=$(cargo metadata --no-deps --format-version 1 | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
    exe=$folder/$target/release/stremio-zen.exe
fi

files=$(mktemp -d)
trap 'rm -rf "$files"' EXIT
cp "$exe" "$files/stremio-zen.exe"
x86_64-w64-mingw32-strip --strip-debug "$files/stremio-zen.exe"
cp "$dll" "$files/libmpv-2.dll"
python3 tools/icon.py "$files"
python3 tools/licences.py "$files/licences.txt"
setup=$out/StremioZen-$version-setup.exe
makensis -V2 -WX -DVERSION="$version" -DFILES="$files" -DOUT="$setup" \
    -DICON="$root/crates/app/assets/icon/stremio-zen.ico" installer/setup.nsi
cd "$out" && sha256sum "$(basename "$setup")" | tee "$(basename "$setup").sha256"
