#!/usr/bin/env python3
"""Makes crates/app/assets/icon/stremio-zen.ico from the two SVGs there. Given a folder, it makes
the setup's pictures there instead, as tools/make-setup.sh does.

    python3 tools/icon.py [FOLDER]

Needs rsvg-convert (librsvg2-bin) and Pillow. Run it after changing a drawing, and commit what it
makes. icon-small.svg is for 40 pixels and less: flat, and drawn on a grid of 32.
"""

import io
import struct
import subprocess
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
ICON = ROOT / "crates/app/assets/icon"
SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]


def drawn(size):
    svg = ICON / ("icon-small.svg" if size <= 40 else "icon.svg")
    command = ["rsvg-convert", "-w", str(size), "-h", str(size), str(svg)]
    return Image.open(io.BytesIO(subprocess.check_output(command))).convert("RGBA")


def bitmap(image):
    """As an icon has it: 32 bits, bottom up, and a mask that nobody reads any more."""
    w, h = image.size
    header = struct.pack("<IiiHHIIiiII", 40, w, 2 * h, 1, 32, 0, 0, 0, 0, 0, 0)
    pixels = image.transpose(Image.Transpose.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    return header + pixels + bytes((w + 31) // 32 * 4 * h)


def icon():
    pictures = []
    for size in SIZES:
        image = drawn(size)
        if size == 256:
            png = io.BytesIO()
            image.save(png, "PNG", optimize=True)
            pictures.append(png.getvalue())
        else:
            pictures.append(bitmap(image))
    at = 6 + 16 * len(SIZES)
    out = struct.pack("<HHH", 0, 1, len(SIZES))
    for size, data in zip(SIZES, pictures):
        out += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    (ICON / "stremio-zen.ico").write_bytes(out + b"".join(pictures))


def setup_pictures(folder):
    """What the setup shows beside its first and last page, and at the top of the others."""
    side = Image.new("RGB", (164 * 2, 314 * 2))
    for y in range(side.height):
        part = y / side.height
        top, bottom = (0x2A, 0x23, 0x40), (0x0D, 0x0B, 0x14)
        shade = tuple(round(a + (b - a) * part) for a, b in zip(top, bottom))
        side.paste(shade, (0, y, side.width, y + 1))
    mark = drawn(192)
    side.paste(mark, ((side.width - 192) // 2, 190), mark)
    side.save(folder / "side.bmp")
    top = Image.new("RGB", (150 * 2, 57 * 2), "white")
    mark = drawn(96)
    top.paste(mark, (top.width - 96 - 12, 9), mark)
    top.save(folder / "top.bmp")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        setup_pictures(Path(sys.argv[1]))
    else:
        icon()
