#!/usr/bin/env python3
"""Addons and an AIOStreams made up on this machine, to try the app without an account or a network.

    python3 tools/demo.py FOLDER [VIDEO]

writes a signed-out profile with its addons into FOLDER and serves them until stopped. Then:

    STREMIO_ZEN_DATA=FOLDER cargo run

VIDEO is what every release plays. SRT files beside it are what the subtitle addon has for it, by
their names: `anything.eng.srt`. Without any it makes some up. The addons answer late on purpose, each by its own delay, and
the second and third have titles of the first under other ids, as real ones do.
"""

import colorsys
import json
import os
import random
import struct
import sys
import time
import urllib.parse
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 7799
BASE = f"http://127.0.0.1:{PORT}"
UUID = "11111111-2222-4333-8444-555555555555"

FIRST = "Silent Paper Hollow Amber Winter Glass Second Northern Velvet Broken Distant Copper".split()
LAST = "Harbour Kingdom Letters Orchard Signal Garden Machine River Lantern Meridian".split()
FILMS = [f"{a} {b}" for a in FIRST for b in LAST]
random.Random(7).shuffle(FILMS)

ADDONS = {
    # name, delay in seconds, catalogs
    "one": ("Cinema One", 0.15, [("movie", "top", "Popular"), ("series", "top", "Popular")]),
    "two": ("Second Reel", 0.6, [("movie", "new", "New this week"), ("series", "new", "Airing now")]),
    "three": ("Slow Projector", 2.5, [("movie", "classic", "Classics"), ("movie", "festival", "Festival")]),
    "four": ("Broken Bulb", 0.3, [("movie", "gone", "Unavailable")]),
}


def film(n, addon="one"):
    kind = "series" if n % 4 == 3 else "movie"
    imdb = f"tt{9000000 + n}"
    meta = {
        "id": imdb if addon != "three" else f"slow:{n}",
        "type": kind,
        "name": FILMS[n] if addon != "two" else f"The {FILMS[n]}",
        "releaseInfo": str(1970 + n * 7 % 55),
        "imdbRating": f"{5 + n % 45 / 10:.1f}",
        "description": f"{FILMS[n]} is a story that was made up for trying this app. Somebody leaves, "
        "somebody stays, and a letter that should have arrived years ago finally does.",
        "poster": f"{BASE}/poster/{n}.png",
        "background": f"{BASE}/wide/{n}.png",
        "genres": ["Drama", "Mystery"],
        "links": [{"name": g, "category": "Genres", "url": "stremio:///discover"} for g in ("Drama", "Mystery")],
    }
    if addon == "three" and n % 2:
        meta["links"].append({"name": "7.0", "category": "imdb", "url": f"https://imdb.com/title/{imdb}"})
    return meta


def picture(n, width, height):
    """A soft gradient with a lit circle, as PNG."""
    hue = n * 0.137 % 1
    top = colorsys.hsv_to_rgb(hue, 0.65, 0.55)
    bottom = colorsys.hsv_to_rgb((hue + 0.12) % 1, 0.8, 0.12)
    x0, y0, r = width * (0.3 + n % 5 / 10), height * (0.25 + n % 3 / 8), min(width, height) * 0.24
    rows = []
    for y in range(height):
        t = y / height
        row = bytearray([0])
        base = [a * (1 - t) + b * t for a, b in zip(top, bottom)]
        for x in range(width):
            lit = 0.28 if (x - x0) ** 2 + (y - y0) ** 2 < r * r else 0
            row += bytes(min(255, int((c + lit) * 255)) for c in base)
        rows.append(bytes(row))
    chunk = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(b"".join(rows), 3)) + chunk(b"IEND", b"")


def releases():
    kinds = [
        ("2160p", "BluRay REMUX", "HEVC", ["DV", "HDR10"], ["Atmos", "TrueHD"], ["7.1"], ["English", "Hindi"], 61.3, True),
        ("2160p", "WEB-DL", "HEVC", ["HDR10+"], ["Atmos", "DD+"], ["5.1"], ["English"], 18.2, True),
        ("2160p", "WEB-DL", "AV1", ["HDR"], ["DD+"], ["5.1"], ["English", "Tamil"], 14.9, False),
        ("1080p", "BluRay", "AVC", [], ["DTS-HD MA"], ["5.1"], ["English"], 12.4, True),
        ("1080p", "WEB-DL", "HEVC", ["10bit"], ["DD+"], ["5.1"], ["English", "Hindi"], 4.8, True),
        ("720p", "WEBRip", "AVC", [], ["AAC"], ["2.0"], ["English"], 1.6, False),
    ]
    found = []
    for i in range(48):
        res, quality, encode, visual, audio, channels, langs, size, cached = kinds[i % 6]
        stream = {
            "url": f"{BASE}/video.mkv",
            "type": "debrid",
            "filename": f"Release.{i}.{res}.mkv",
            "size": size * 2**30 * (1 - i / 100),
            "addon": ["Torrentio", "Comet", "MediaFusion"][i % 3],
            "service": "Debrid",
            "cached": cached,
            "bingeGroup": f"demo|{i % 6}",
            "parsedFile": {
                "resolution": res, "quality": quality, "encode": encode, "releaseGroup": f"GROUP{i % 9}",
                "visualTags": visual, "audioTags": audio, "audioChannels": channels, "languages": langs,
            },
        }
        if i % 11 == 10:
            stream.update(url=None, infoHash="0" * 40, cached=None)
        found.append(stream)
    return found


def captions(video):
    """Subtitle files by name."""
    folder = os.path.dirname(video or "")
    found = {}
    for name in sorted(os.listdir(folder) if folder else []):
        if name.endswith(".srt") and name.count(".") > 1:
            with open(os.path.join(folder, name), "rb") as file:
                found[name] = file.read()
    if found:
        return found
    time_of = lambda s: f"{s // 3600:02}:{s // 60 % 60:02}:{s % 60:02},000"
    lines = [f"{n + 1}\n{time_of(4 * n + 2)} --> {time_of(4 * n + 5)}\nLine {n + 1} of this film.\n" for n in range(1500)]
    return {f"{lang}{n}.{lang}.srt": "\n".join(lines).encode()
            for lang, many in (("eng", 9), ("hin", 2), ("fre", 1)) for n in range(many)}


class Server(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    video = None

    def log_message(self, *_):
        pass

    def send(self, body, kind="application/json", status=200, more=()):
        if not isinstance(body, bytes):
            body = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        for name, value in more:
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        parts = urllib.parse.unquote(url.path).strip("/").split("/")
        try:
            self.answer(parts)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def answer(self, parts):
        if parts[0] in ("poster", "wide"):
            size = (300, 450) if parts[0] == "poster" else (640, 360)
            return self.send(picture(int(parts[1][:-4]), *size), "image/png")
        if parts == ["api", "v1", "health"]:
            return self.send({"success": True, "data": {}})
        if parts == ["api", "v1", "search"]:
            time.sleep(1.2)
            errors = [{"title": "Comet", "description": "timed out"}]
            return self.send({"success": True, "data": {"results": releases(), "errors": errors}})
        if parts[0] == "video.mkv" and self.video:
            return self.play()
        if parts[0] == "captions" and parts[1] == "subtitles":
            time.sleep(0.8)
            return self.send({"subtitles": [
                {"id": name, "lang": name.split(".")[-2], "url": f"{BASE}/srt/{urllib.parse.quote(name)}"}
                for name in captions(self.video)
            ]})
        if parts[0] == "srt":
            time.sleep(0.3)
            return self.send(captions(self.video)[parts[1]], "application/x-subrip")
        if parts[0] in ADDONS and parts[1] == "catalog":
            return self.catalog(parts[0], parts[2:])
        if parts[0] in ADDONS and parts[1] == "meta":
            time.sleep(0.2)
            n = int(parts[3][:-5].lstrip("t")) - 9000000
            meta = film(n) | {"runtime": "1h 52m"}
            if meta["type"] == "series":
                meta["videos"] = [
                    {
                        "id": f"{meta['id']}:{s}:{e}", "season": s, "episode": e, "title": f"{FILMS[(n + s * 9 + e) % 120]}",
                        "released": f"20{18 + s}-0{e}-05T00:00:00.000Z", "thumbnail": f"{BASE}/wide/{n + s * 9 + e}.png",
                        "overview": "Two people wait for a train that has already left.",
                    }
                    for s in (1, 2) for e in range(1, 9)
                ]
            return self.send({"meta": meta})
        self.send({"error": "not here"}, status=404)

    def catalog(self, addon, rest):
        time.sleep(ADDONS[addon][1])
        if addon == "four":
            return self.send(b"<html>", "text/html", 502)
        kind = rest[0]
        extra = dict(urllib.parse.parse_qsl(rest[2][:-5])) if len(rest) > 2 else {}
        wanted = [n for n in range(len(FILMS)) if (n % 4 == 3) == (kind == "series")]
        if "search" in extra:
            words = extra["search"].lower().split()
            wanted = [n for n in wanted if all(w in FILMS[n].lower() for w in words)]
        else:
            offset = {"one": 0, "two": 11, "three": 30}[addon] + len(rest[1])
            wanted = wanted[offset:] + wanted[:offset]
        self.send({"metas": [film(n, addon) for n in wanted[:60]]})

    def play(self):
        size = os.path.getsize(self.video)
        start = int((self.headers.get("range") or "bytes=0-").split("=")[1].split("-")[0])
        with open(self.video, "rb") as file:
            file.seek(start)
            body = file.read(4 << 20)
        end = start + len(body) - 1
        more = [("content-range", f"bytes {start}-{end}/{size}"), ("accept-ranges", "bytes")]
        self.send(body, "video/x-matroska", 206, more)


def profile():
    def manifest(id, name, catalogs, resources):
        return {
            "id": id, "name": name, "version": "1.0.0", "types": ["movie", "series"], "resources": resources,
            "idPrefixes": ["tt"],
            "catalogs": [{"type": t, "id": i, "name": n, "extra": [{"name": "search"}]} for t, i, n in catalogs],
        }

    addons = [
        {"transportUrl": f"{BASE}/{id}/manifest.json", "flags": {},
         "manifest": manifest(id, name, catalogs, ["catalog", "meta"] if id == "one" else ["catalog"])}
        for id, (name, _, catalogs) in ADDONS.items()
    ]
    link = f"{BASE}/stremio/{UUID}/demo/manifest.json"
    addons.append({"transportUrl": link, "flags": {}, "manifest": manifest("aio", "AIOStreams", [], ["stream"])})
    addons.append({"transportUrl": f"{BASE}/captions/manifest.json", "flags": {},
                   "manifest": manifest("captions", "Open Captions", [], ["subtitles"])})
    return addons


SETTINGS = {
    "interfaceLanguage": "eng", "interfaceScale": 100, "interfaceTheme": None, "hideSpoilers": False,
    "gamepadSupport": False, "streamingServerUrl": "http://127.0.0.1:11470/", "playerType": None,
    "bingeWatching": True, "playInBackground": True, "hardwareDecoding": True, "gpuVideoProcessing": False,
    "videoMode": None, "frameRateMatchingStrategy": "Disabled", "nextVideoNotificationDuration": 35000,
    "audioPassthrough": False, "audioLanguage": "eng", "secondaryAudioLanguage": None, "subtitlesLanguage": "eng",
    "secondarySubtitlesLanguage": None, "subtitlesAutoSelect": True, "subtitlesSize": 100, "subtitlesFont": "Roboto",
    "subtitlesBold": False, "subtitlesOffset": 5, "subtitlesTextColor": "#FFFFFFFF",
    "subtitlesBackgroundColor": "#00000000", "subtitlesOutlineColor": "#000000", "subtitlesOpacity": 100,
    "assSubtitlesStyling": False, "escExitFullscreen": True, "seekTimeDuration": 10000,
    "seekShortTimeDuration": 3000, "pauseOnMinimize": False, "quitOnClose": True, "surroundSound": False,
    "streamingServerWarningDismissed": None, "serverInForeground": False, "sendCrashReports": False,
    "discordRpcEnabled": False, "profileLockTimeout": None,
}


def library():
    """Six titles left halfway."""
    items = {}
    for i, n in enumerate((3, 0, 7, 2, 11, 5)):
        about = film(n)
        day = f"2026-12-{20 - i}T20:00:00Z"
        items[about["id"]] = {
            "_id": about["id"], "name": about["name"], "type": about["type"], "poster": about["poster"],
            "posterShape": "poster", "removed": False, "temp": False, "_ctime": day, "_mtime": day,
            "state": {
                "lastWatched": day, "timeWatched": 1000000, "timeOffset": (i + 1) * 900000,
                "overallTimeWatched": 1000000, "timesWatched": 0, "flaggedWatched": 0, "duration": 6720000,
                "video_id": f"{about['id']}:1:{i + 2}" if about["type"] == "series" else about["id"],
                "watched": None, "noNotif": False,
            },
            "behaviorHints": {},
        }
    return {"uid": None, "items": items}


def main():
    folder = sys.argv[1]
    Server.video = sys.argv[2] if len(sys.argv) > 2 else None
    core = os.path.join(folder, "core")
    os.makedirs(core, exist_ok=True)
    files = {
        "profile": {"auth": None, "addons": profile(), "settings": SETTINGS},
        "library_recent": library(),
        "schema_version": 31,  # stremio-core's SCHEMA_VERSION
    }
    for name, content in files.items():
        with open(os.path.join(core, f"{name}.json"), "w") as file:
            json.dump(content, file)
    print(f"Serving on {BASE}. Stop with Ctrl+C.", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Server).serve_forever()


if __name__ == "__main__":
    main()
