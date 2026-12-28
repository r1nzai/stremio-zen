#!/usr/bin/env python3
r"""Addons and an AIOStreams made up on this machine, to try the app without an account or a network.

    python3 tools/demo.py FOLDER [VIDEO]

writes a signed-out profile with its addons into FOLDER and serves them until stopped. Then:

    STREMIO_ZEN_DATA=FOLDER cargo run

With STREMIO=premium (or expired, or free) the profile is signed in to a made-up account of that
kind, and a made-up Stremio answers for it. The app has to be sent there, and to nowhere else:

    HTTPS_PROXY=http://127.0.0.1:7798 NO_PROXY=127.0.0.1 SSL_CERT_FILE=FOLDER/stremio.pem \\
        STREMIO_ZEN_DATA=FOLDER cargo run

The account is linked to Trakt, with TRAKT=expired it was, and with TRAKT=none it isn't. What the app
tells Stremio for it is printed.

With OUT=yes nobody is signed in at first; any address and password will do.

With PROFILES=yes it has three profiles: the account's own, one with a PIN (1234) that can't change
addons, and one without. They can be added to, changed and deleted.

With ADDONS=FILE the account has the addons in FILE too. Nobody answers for those here.

The same address is a made-up Trakt, for any client ID; put `made-up-app` in Settings. It has no
sign-in page: open the redirect address yourself, with any `code` and the `state` from the address the
app opened. What the app tells it is printed. While there's a file called `trakt-is-gone` in FOLDER it
can't be reached. The Windows build looks for the certificate in the machine's own store, so under Wine
it has to be put there first.

It's a made-up GitHub too, with three new versions of the app. While there's a file called
`github-is-gone` in FOLDER it only answers with an error.

While there's a file called `addons-wait` in FOLDER no addon answers, and with `pictures-wait` no picture
comes: what stands in for either can be looked at for as long as it takes.

Once there's a file called `something-new` in FOLDER, every other series in the library has a new
episode. The app asks for those every six hours.

The made-up AIOStreams' password is `made-up`. One of its sources, NZBHydra2, can't be turned on, to see
a save refused.

With PICTURES=white, black or busy all posters and stills are that.

With BARE="one trakt" the catalogs of those addons have no large pictures (`trakt` is Stremio's own, for
an account that's linked to it), and with `meta` among them no title has one. With MANY=30 AIOStreams has
that many catalogs, of which some have the same name, and that many sources more.

With LACKS=catalogs none of the addons has a catalog, and nothing was ever watched.

With SILENT=yes Second Reel describes titles too. It stands first and never says who is in them, as some
addons don't; what Cinema One says of that has to show all the same.

With EPISODES=300 a series has seasons as long as the longest there are.

VIDEO is what every release plays. SRT files beside it are what the subtitle addon has for it, by
their names: `anything.eng.srt`. Without any it makes some up. The addons answer late on purpose, each by its own delay, and
the second and third have titles of the first under other ids, as real ones do.
"""

import base64
import colorsys
import json
import os
import random
import ssl
import struct
import subprocess
import sys
import threading
import time
import urllib.parse
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 7799
BASE = f"http://127.0.0.1:{PORT}"
STREMIO = os.environ.get("STREMIO")
# To see what stands on a picture: white, black or busy ones.
PICTURES = os.environ.get("PICTURES")
# What the account knows of Trakt: linked, expired or none.
LINK = os.environ.get("TRAKT", "linked") if STREMIO else "none"
USER = "made-up"
# Who else watches with the account. Each has a library and addons of its own.
PEOPLE = {
    USER: {"name": "Ada", "avatar": 2},
    "made-up-kid": {"name": "Bo", "avatar": 7, "hasPin": True, "canManageAddons": False},
    "made-up-guest": {"name": "Somebody with a rather long name", "gravatar": None},
} if os.environ.get("PROFILES") else {}
PINS = {"made-up-kid": "1234"}
# Whose catalogs have no large pictures.
BARE = os.environ.get("BARE", "").split()
SILENT = os.environ.get("SILENT")
LACKS = os.environ.get("LACKS")
# In each season of a series that's opened.
EPISODES = int(os.environ.get("EPISODES", 8))
UUID = "11111111-2222-4333-8444-555555555555"

FIRST = "Silent Paper Hollow Amber Winter Glass Second Northern Velvet Broken Distant Copper".split()
LAST = "Harbour Kingdom Letters Orchard Signal Garden Machine River Lantern Meridian".split()
FILMS = [f"{a} {b}" for a in FIRST for b in LAST]
random.Random(7).shuffle(FILMS)
# Names as long as any there are, and no pictures for the first few.
LONG = {0: "The Night the Last Lamplighter of a Small Town by the Northern Sea Forgot His Ladder and Had to Ask "
        "Every Neighbour on the Street for a Chair Until the Morning Came Without Anybody Noticing at All",
        1: "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft", 2: "Short",
        3: "A Series With Quite a Long Name About Two Sisters and a Lighthouse",
        4: "What the Old Clockmaker Said to the Travelling Circus on the Day That All of the Clocks in the City "
        "Stopped at Once and Nobody Came to Ask Him Why"} if os.environ.get("LONG") else {}
for n in LONG:
    FILMS[n] = LONG[n]
GENRES = ["Mystery", "Comedy", "Drama", "Science fiction"]

ADDONS = {
    # name, delay in seconds, catalogs
    "one": ("Cinema One", 0.15, [("movie", "top", "Popular"), ("series", "top", "Popular")]),
    "two": ("Second Reel", 0.6, [("movie", "new", "New this week"), ("series", "new", "Airing now")]),
    "three": ("Slow Projector", 2.5, [("movie", "classic", "Classics"), ("movie", "festival", "Festival")]),
    "four": ("Broken Bulb", 0.3, [("movie", "gone", "Unavailable")]),
}


# AIOStreams' own, passed on from others under a number of theirs.
MANY = [("movie" if n % 2 else "series", f"a{n % 3}f.{'tmdb' if n % 3 else 'imdb'}.{'top_rated' if n % 5 else 'top'}_{n // 6}",
         ["Popular", "Top rated", "On Netflix", "Of the year", "For the family"][n // 6 % 5])
        for n in range(int(os.environ.get("MANY", 0)))]


def bare(addon, metas):
    """What the addon's catalog has, without large pictures if it's one of those."""
    return [{key: meta[key] for key in meta if key != "background" or addon not in BARE} for meta in metas]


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
    if n in LONG and n < 4:
        del meta["poster"], meta["background"]
    if addon == "three" and n % 2:
        meta["links"].append({"name": "7.0", "category": "imdb", "url": f"https://imdb.com/title/{imdb}"})
    return meta


CAST = [f"{a} {b}" for a in "Mira Teo Anouk Ravi Selma Idris Wanda Pavel".split() for b in "Lindqvist Okafor Marchetti".split()]
ROLES = ["The baker", "Captain Ilse Vandermeer of the northern line", "Tomas", "Her sister", "A stranger"]


def credits(n, meta):
    """Who's in it, as Cinemeta says it: by links and by names. Every third has roles and photos too, as AIOMetadata has
    them, and every fifth says nothing."""
    if n % 5 == 4:
        return {}
    cast = [CAST[(n * 7 + at * 5) % len(CAST)] for at in range(4 + n * 5 % 19)]
    cast = list(dict.fromkeys(cast))
    made = [CAST[(n + 3) % len(CAST)], CAST[(n + 9) % len(CAST)]]
    search = lambda name: "stremio:///search?search=" + urllib.parse.quote(name)
    link = lambda name, category, url: {"name": name, "category": category, "url": url}
    links = meta["links"] + [
        link(meta["imdbRating"], "imdb", f"https://imdb.com/title/{meta['id']}"),
        link(meta["name"], "share", f"https://www.strem.io/s/{meta['type']}/made-up-{n}"),
    ]
    links += [link(name, "Cast", search(name)) for name in cast[:4]]
    links += [link(name, "Directors", search(name)) for name in made[:1 + n % 2]] + [link(made[1], "Writers", search(made[1]))]
    links[:2] = [link(g, "Genres", "stremio:///discover/" + urllib.parse.quote(f"{BASE}/one/manifest.json", "")
                      + f"/{meta['type']}/top?genre={g}") for g in meta["genres"]]
    if n % 2:
        links.append(link(FILMS[n + 4 if n < 116 else 0], "Franchise", f"stremio:///detail/{meta['type']}/tt{9000004 + n}"))
    said = {"links": links, "cast": cast, "director": made[:1 + n % 2], "writer": made[1:],
            "trailerStreams": [{"title": meta["name"], "ytId": "aqz-KE-bpKQ"}]}
    if n % 2 == 0:
        said["logo"] = f"{BASE}/logo/{n}.png"
    if n % 3 == 0:
        said["app_extras"] = {"cast": [
            {"name": name, "character": ROLES[at % 5] if at % 6 != 5 else None, "photo": f"{BASE}/poster/{at}.png" if at % 4 != 3 else None}
            for at, name in enumerate(cast)]}
    return said


def lettering(n):
    """A logo: bars like letters on nothing, wide or nearly square."""
    width, height = (800, 180) if n % 4 else (500, 310)
    lit = bytes(b for x in range(width) for b in ((255, 236, 200, 255) if x % 60 < 34 else (0, 0, 0, 0)))
    dark = bytes(b for x in range(width) for b in ((255, 236, 200, 255) if x % 60 < 14 else (0, 0, 0, 0)))
    rows = b"".join(b"\0" + (lit if y % 90 < 26 else dark) for y in range(height))
    chunk = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) \
        + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def picture(n, width, height, rated=False):
    """A soft gradient with a lit circle, as PNG. A rating is a bright bar at its foot."""
    hue = n * 0.137 % 1
    top = colorsys.hsv_to_rgb(hue, 0.65, 0.55)
    bottom = colorsys.hsv_to_rgb((hue + 0.12) % 1, 0.8, 0.12)
    if n % 9 == 4:  # some are nearly white
        top, bottom = (0.96, 0.94, 0.9), (0.9, 0.92, 0.95)
    if PICTURES in ("white", "black"):
        top = bottom = (1.0, 1.0, 1.0) if PICTURES == "white" else (0.0, 0.0, 0.0)
    x0, y0, r = width * (0.3 + n % 5 / 10), height * (0.25 + n % 3 / 8), min(width, height) * 0.24
    rows = []
    for y in range(height):
        t = y / height
        row = bytearray([0])
        base = [a * (1 - t) + b * t for a, b in zip(top, bottom)]
        if rated and t > 0.9:
            full = width * (n % 5 + 5) // 10
            rows.append(bytes(row) + b"\xff\xc8\x3c" * full + b"\x1e\x1e\x1e" * (width - full))
            continue
        if PICTURES == "busy":  # small squares, as light and as dark as they come
            rows.append(bytes(row) + b"".join((b"\xff\xff\xff", b"\x10\x10\x10")[(x // 6 + y // 6) % 2] for x in range(width)))
            continue
        for x in range(width):
            lit = 0.28 if (x - x0) ** 2 + (y - y0) ** 2 < r * r else 0
            row += bytes(min(255, int((c + lit) * 255)) for c in base)
        rows.append(bytes(row))
    chunk = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(b"".join(rows), 3)) + chunk(b"IEND", b"")


# When a release that wasn't cached was asked for, by its link; and how many seconds that takes.
ASKED, TAKES = {}, int(os.environ.get("TAKES", 50))


def is_there(key):
    return key in ASKED and time.time() - ASKED[key] > TAKES


def is_listed(key):
    """Whether AIOStreams has seen it in the service's own list."""
    return key in ASKED and time.time() - ASKED[key] > TAKES * 0.4


def releases(video):
    """For the film or episode with this id. Nothing is cached of a third episode, nor of every tenth film."""
    n, _, place = video.lstrip("t").partition(":")
    n = int(n or 0) - 9000000
    name = FILMS[n % 120].replace(" ", ".") + "".join(f".{a}{int(b):02}" for a, b in zip("SE", place.split(":")) if b)
    none_cached = place.endswith(":3") if place else n % 10 == 4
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
        cached = cached and not none_cached
        key = f"{video}/{i}".replace(":", "-").replace("/", "-")
        file = f"{name}.{res}.{quality.replace(' ', '.')}.{encode}-GROUP{i % 9}.mkv"
        stream = {
            # As AIOStreams links to a debrid service: who, what to try instead, the file, the title, its name.
            "url": f"{BASE}/video.mkv" if cached else f"{BASE}/api/v1/debrid/playback/who/0.3.instead/{key}/title/{file}",
            "type": "debrid",
            # Some are named by their folder alone, and one was filed under the wrong title.
            "filename": "01.mkv" if i % 6 == 4 else "Something.Else.Entirely.S01E01.1080p.WEB.mkv" if i == 9 else file,
            "folderName": f"{name} {res} {quality} Complete [GROUP{i % 9}]" if i % 6 == 4 or i == 9 else None,
            "size": size * 2**30 * (1 - i / 100),
            "addon": ["Torrentio", "Comet", "MediaFusion"][i // 2 % 3],
            "service": "Debrid",
            "cached": cached or is_there(key),
            "bingeGroup": f"demo|{i % 6}",
            "parsedFile": {
                "resolution": res, "quality": quality, "encode": encode, "releaseGroup": f"GROUP{i % 9}",
                "visualTags": visual, "audioTags": audio, "audioChannels": channels, "languages": langs,
            },
        }
        stream["infoHash"] = f"{i:040x}"
        stream["library"] = is_listed(key)
        if i % 12 == 8:
            # From an addon with links of its own, which says "downloading" of what never comes.
            stream.update(addon="StremThru Torz", filename=f"{name}.{res}", url=f"{BASE}/torz//strem/{key}/-1/{name}.{res}")
        if i == 15:
            stream.update(parsedFile={"resolution": None}, filename=f"{name}.mkv".replace(".", " ", 2))
        if i % 11 == 10:
            stream.update(url=None, cached=None)
        found.append(stream)
    return found


def plain_streams():
    """As most addons say it: in words, with the file's name in the middle."""
    return [
        {"name": "[RD+] Plain\n4k DV", "title": "A.Film.2160p.WEB-DL.DDP5.1.DV.H.265-PLAIN.mkv\n👤 12 💾 17.4 GB ⚙️ Site\n🇬🇧 / 🇮🇳",
         "url": f"{BASE}/video.mkv?plain", "behaviorHints": {"filename": "A.Film.2160p.WEB-DL.DDP5.1.DV.H.265-PLAIN.mkv", "bingeGroup": "plain|4k"}},
        {"name": "[RD download] Plain\n1080p", "title": "A.Film.1080p.BluRay.x264-PLAIN.mkv\n💾 9.8 GB", "url": f"{BASE}/video.mkv?plain2"},
        {"name": "Plain\n720p", "title": "A film, from a server", "infoHash": "1" * 40},
        {"name": "Plain", "title": "A film without any details", "url": f"{BASE}/video.mkv?plain3"},
    ]


def others():
    """Addons that aren't installed yet. The first has streams, the second only leads to a shop."""
    def one(path, id, name, about, resources, **hints):
        return {"transportUrl": f"{BASE}/{path}/manifest.json", "flags": {"official": path == "shop"}, "manifest": {
            "id": id, "name": name, "version": "1.2.3", "description": about, "types": ["movie", "series"],
            "resources": resources, "catalogs": [], "idPrefixes": ["tt"], "behaviorHints": hints,
            "logo": f"{BASE}/poster/{len(name)}.png"}}
    return [
        one("plain", "plain", "Plain Streams", "Streams as most addons say them.", ["stream"], configurable=True),
        one("shop", "shop", "Shop Window", "Where a film can be rented.\nIt opens in a browser.", ["stream"]),
        one("unset", "unset", "Needs a Key", "Nothing until it has been set up.", ["stream"], configurable=True, configurationRequired=True),
    ] + [one(f"extra{n}", f"extra{n}", f"{FILMS[n]} Addon", "One more of a long list, with a description that goes on for "
             "longer than there's room for in one line of the list.", ["catalog", "meta"]) for n in range(60)]


def coming(n):
    """A series with its episodes on their days, as Cinemeta has it for the calendar: weekly, or all of a season at once."""
    midnight = time.time() // 86400 * 86400
    all_at_once = n % 3 == 0
    # An evening for some, a day alone for the others.
    hour = (n % 5) * 3.5 * 3600
    return film(n) | {"videos": [
        {"id": f"tt{9000000 + n}:{s}:{e}", "season": s, "episode": e, "title": f"{FILMS[(n + s * 9 + e) % 120]}",
         "thumbnail": f"{BASE}/wide/{n + s * 9 + e}.png",
         "released": time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(
             midnight + hour + ((s - 2) * 90 + n % 11 - 5 + (0 if all_at_once else 7 * (e - 3))) * 86400))}
        for s in (1, 2) for e in range(1, 9)
    ]}


def just_out(n):
    """A series whose first season came out long ago, and whose next episode an hour ago, once there's something new."""
    hour = lambda ago: time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(time.time() - ago * 3600))
    episode = lambda s, e, ago: {"id": f"tt{9000000 + n}:{s}:{e}", "season": s, "episode": e, "title": "Out", "released": hour(ago)}
    videos = [episode(1, e, 90000) for e in range(1, 9)]
    if n % 8 == 3 and os.path.exists(os.path.join(sys.argv[1], "something-new")):
        videos.append(episode(2, 1, 1))
    return film(n) | {"videos": videos}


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


# The user's configuration at the made-up AIOStreams. Its password is "made-up".
SETUP = {
    "uuid": UUID, "addonName": "AIOStreams", "formatter": {"id": "gdrive"}, "sortCriteria": {"global": []},
    "presets": [
        {"type": kind, "instanceId": f"i{n}", "enabled": n not in (2, 6), "options": {"name": name, "timeout": 6500}}
        for n, (kind, name) in enumerate([
            ("torrentio", "Torrentio"), ("comet", "Comet"), ("mediafusion", "MediaFusion"), ("stremthru-torz", ""),
            ("jackettio", "Jackettio"), ("torbox-search", "TorBox Search"), ("nzbhydra", "NZBHydra2"), ("library", "My own files"),
            *(("custom", f"Another one, {n}") for n in range(int(os.environ.get("MANY", 0))))])
    ],
    "services": [
        {"id": "torbox", "enabled": True, "credentials": {"apiKey": "made-up"}},
        {"id": "realdebrid", "enabled": False, "credentials": {"apiKey": "made-up"}},
        {"id": "premiumize", "enabled": False, "credentials": {}},
    ],
    "excludedResolutions": ["240p", "144p", "360p"],
    "rpdbApiKey": "made-up",
}


def kept(one):
    """Whether the configuration lets this release through."""
    if SETUP.get("excludeUncached") and not one["cached"]:
        return False
    return one["parsedFile"]["resolution"] not in SETUP["excludedResolutions"] and any(
        source["enabled"] and one["addon"] in (source["options"].get("name"), "StremThru Torz") for source in SETUP["presets"])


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

    def owner(self):
        """Whether it's the user, by the password itself. Tells them if it isn't."""
        said = self.headers.get("authorization", "")
        if said == "Basic " + base64.b64encode(f"{UUID}:made-up".encode()).decode():
            return True
        self.send({"success": False, "detail": None, "data": None, "error": {
            "code": "USER_INVALID_DETAILS", "message": "Invalid UUID or password"}}, status=401)

    def do_PUT(self):
        global SETUP
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        time.sleep(3)
        if not self.owner():
            return
        config = asked["config"]
        # One of them can't be turned on, to see what's said then.
        if any(source["type"] == "nzbhydra" and source["enabled"] and "url" not in source["options"] for source in config["presets"]
               ) and not any(source["type"] == "nzbhydra" and source["enabled"] for source in SETUP["presets"]):
            return self.send({"success": False, "detail": None, "data": None, "error": {
                "code": "USER_INVALID_CONFIG", "message": "NZBHydra2: the option NZBHydra URL is required"}}, status=400)
        changed = {key for key in SETUP.keys() | config.keys() if SETUP.get(key) != config.get(key)}
        print("AIOStreams was changed:", {key: config.get(key) for key in changed}, flush=True)
        SETUP = config
        self.send({"success": True, "data": {"uuid": UUID}})

    def do_POST(self):
        """Only how the captions fit, which Stremio's own addon says for premium."""
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        print("subsync:", asked["extra"], flush=True)
        self.send({"subtitles": [
            {"id": name, "lang": name.split(".")[-2], "url": f"{BASE}/srt/{urllib.parse.quote(name)}",
             **({"subGroup": 1, "subGroupOffset": -2750} if name.startswith("late") else {})}
            for name in captions(self.video)
        ]})

    def answer(self, parts):
        held = "pictures-wait" if parts[0] in ("poster", "wide", "logo") or "posters" in parts else "addons-wait"
        while os.path.exists(os.path.join(sys.argv[1], held)):
            time.sleep(0.1)
        if parts[0] in ("poster", "wide"):
            size = (300, 450) if parts[0] == "poster" else (640, 360)
            return self.send(picture(int(parts[1][:-4]), *size), "image/png")
        if parts == ["api", "v1", "health"]:
            return self.send({"success": True, "data": {}})
        if parts == ["api", "v1", "search"]:
            time.sleep(1.2)
            errors = [{"title": "Comet", "description": "timed out"}]
            video = urllib.parse.parse_qs(self.path.split("?")[1])["id"][0]
            return self.send({"success": True, "data": {"results": [one for one in releases(video) if kept(one)], "errors": errors}})
        if parts[:4] == ["api", "v1", "debrid", "playback"]:
            return self.debrid(*parts[5:7])
        if parts[0] == "torz":
            print("torz:", self.path.split("?")[0], flush=True)
            if parts[1] == "":
                return self.send(b"", status=301, more=[("location", self.path.replace("//", "/"))])
            time.sleep(2)
            return self.send(b"", status=302, more=[("location", f"{BASE}/v0/store/_/static/downloading.mp4")])
        if parts == ["api", "v1", "user"]:
            time.sleep(0.6)
            return self.owner() and self.send({"success": True, "data": {"userData": SETUP, "encryptedPassword": "demo"}})
        if parts[:3] == ["api", "v1", "posters"]:
            n = int(urllib.parse.parse_qs(self.path.split("?")[1])["id"][0].lstrip("t")) - 9000000
            # It has none of some, and passes on the one it was given.
            if n % 5 == 2:
                back = urllib.parse.parse_qs(self.path.split("?")[1])["fallback"][0]
                return self.send(b"", status=301, more=[("location", back)])
            return self.send(picture(n, 300, 450, rated=True), "image/png")
        if parts[0] == "stremio" and "catalog" in parts:
            time.sleep(0.4)
            kind, id = parts[-2], parts[-1][:-5]
            first = 30 + sum(map(ord, id)) % 40
            wanted = [n for n in range(first, first + 48) if (n % 4 == 3) == (kind == "series")]
            return self.send({"metas": bare("aio", [film(n) for n in wanted])})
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
        if parts[0] == "logo":
            return self.send(lettering(int(parts[1][:-4])), "image/png")
        if parts[0] in ADDONS and parts[1] == "catalog":
            return self.catalog(parts[0], parts[2:])
        if parts[0] in ADDONS and parts[1] == "meta":
            time.sleep(0.2 if parts[0] == "two" else 0.6 if SILENT else 0.2)
            n = int(parts[3][:-5].lstrip("t")) - 9000000
            meta = bare("meta", [film(n)])[0] | {"runtime": "1h 52m"}
            if meta["type"] == "series":
                meta["videos"] = [
                    {
                        "id": f"{meta['id']}:{s}:{e}", "season": s, "episode": e, "title": f"{FILMS[(n + s * 9 + e) % 120]}",
                        "released": f"20{18 + s}-0{min(e, 8)}-05T00:00:00.000Z", "thumbnail": f"{BASE}/wide/{n + s * 9 + e}.png",
                        "overview": "Two people wait for a train that has already left.",
                    }
                    for s in (1, 2) for e in range(1, EPISODES + 1)
                ]
            if n % 20 == 11:
                # As an addon for something else than episodes would have it.
                meta["videos"] = []
            said = {} if parts[0] == "two" else credits(n, meta)
            return self.send({"meta": meta | said})
        if parts[-1] == "manifest.json":
            found = [a["manifest"] for a in ACCOUNT if a["transportUrl"].endswith("/" + "/".join(parts))]
            found += [a["manifest"] for a in others() if a["transportUrl"].endswith("/" + "/".join(parts))]
            time.sleep(0.6)
            return self.send(found[0]) if found else self.send({"error": "not here"}, status=404)
        if parts[-1] == "configure":
            return self.send(b"<h1>Set it up here</h1>", "text/html")
        if "addon_catalog" in parts:
            parts = parts[parts.index("addon_catalog") - 1:]
            time.sleep(0.8)
            return self.send({"addons": [a for a in others() if parts[3].endswith("community.json") or a["flags"]["official"]]})
        if parts[0] in ("plain", "shop") and "stream" in parts:
            time.sleep(3 if parts[0] == "plain" else 0.4)
            return self.send({"streams": plain_streams() if parts[0] == "plain" else [
                {"name": "Shop", "title": "Rent it", "externalUrl": f"{BASE}/shop/page"}]})
        self.send({"error": "not here"}, status=404)

    def debrid(self, instead, key):
        """A release that has to be cached first. Every fifth is refused, every seventh fails."""
        n = int(key.split("-")[-1])
        print("debrid:", key, "instead:", instead, "range:", self.headers.get("range"), flush=True)
        time.sleep(1.5)
        if is_there(key):
            return self.send(b"", status=307, more=[("location", f"{BASE}/video.mkv")])
        notice = "store_limit_exceeded" if n % 5 == 0 else "500" if n % 7 == 0 else "downloading"
        if notice == "downloading":
            ASKED.setdefault(key, time.time())
        self.send(b"", status=307, more=[("location", f"/static/{notice}.mp4")])

    def catalog(self, addon, rest):
        time.sleep(ADDONS[addon][1])
        if addon == "four":
            return self.send(b"<html>", "text/html", 502)
        kind = rest[0]
        extra = dict(urllib.parse.parse_qsl(rest[2][:-5])) if len(rest) > 2 else {}
        wanted = [n for n in range(len(FILMS)) if (n % 4 == 3) == (kind == "series")]
        if "search" in extra:
            words = extra["search"].lower().split()
            # By who's in it too, as Cinemeta does.
            said = lambda n: " ".join([FILMS[n], *credits(n, film(n)).get("cast", [])]).lower()
            wanted = [n for n in wanted if all(w in said(n) for w in words)]
        elif "calendarVideosIds" in extra:
            return self.send({"metasDetailed": [coming(int(id[2:]) - 9000000) for id in extra["calendarVideosIds"].split(",")]})
        elif "lastVideosIds" in extra:
            known = [int(id[2:]) - 9000000 for id in extra["lastVideosIds"].split(",")]
            return self.send({"metasDetailed": [just_out(n) for n in known]})
        elif addon == "one":
            # Pages of 30, by genre; the third page of Mystery never comes.
            genre, skip = extra.get("genre"), int(extra.get("skip", 0))
            if genre in GENRES[1:]:
                wanted = [n for n in wanted if n % 3 == GENRES.index(genre) - 1]
            if genre == "Mystery" and skip >= 60:
                return self.send(b"<html>", "text/html", 502)
            return self.send({"metas": bare(addon, [film(n, addon) for n in wanted[skip:skip + 30]])})
        else:
            offset = {"one": 0, "two": 11, "three": 30}[addon] + len(rest[1])
            wanted = wanted[offset:] + wanted[:offset]
        self.send({"metas": bare(addon, [film(n, addon) for n in wanted[:60]])})

    def play(self):
        size = os.path.getsize(self.video)
        start, last = (self.headers.get("range") or "bytes=0-").split("=")[1].split("-")
        start, last = int(start), int(last or size)
        with open(self.video, "rb") as file:
            file.seek(start)
            body = file.read(min(4 << 20, last - start + 1))
        end = start + len(body) - 1
        more = [("content-range", f"bytes {start}-{end}/{size}"), ("accept-ranges", "bytes")]
        self.send(body, "video/x-matroska", 206, more)


class Stremio(BaseHTTPRequestHandler):
    """api.strem.io for one account, behind a proxy that lets nothing else through."""
    protocol_version = "HTTP/1.1"
    tls = None

    def log_message(self, *_):
        pass

    def do_CONNECT(self):
        self.host = self.path.removesuffix(":443")
        if self.host not in HOSTS:
            print("kept from", self.path, flush=True)
            return self.send_error(502)
        self.send_response(200)
        self.end_headers()
        self.wfile.flush()
        self.connection = self.tls.wrap_socket(self.connection, server_side=True)
        self.rfile, self.wfile = self.connection.makefile("rb"), self.connection.makefile("wb", 0)
        self.close_connection = False

    def do_GET(self):
        if self.host == "images.metahub.space":
            _, kind, _, imdb, _ = self.path.split("/")
            size = (300, 450) if kind == "poster" else (1280, 720)
            return self.picture(picture(int(imdb[2:]) - 9000000, *size))
        if self.host == "api.github.com" and os.path.exists(os.path.join(sys.argv[1], "github-is-gone")):
            return self.answer(503, {})
        if self.host == "api.github.com":
            # Three new versions, for the Updates page.
            commits = [{"commit": {"message": f"0.99.{n}: something new"}} for n in range(3)]
            return self.answer(200, {"ahead_by": 3, "commits": commits})
        if self.host == "www.strem.io":
            return self.answer(*stremios_trakt(self.path))
        if self.host == "www.stremio.com":
            return self.picture(picture(int(self.path.split("-")[-1].split(".")[0]) * 9 + 5, 256, 256))
        if self.host == "likes.stremio.com":
            asked = dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(self.path).query))
            return self.answer(200, {"status": LIKES.get(asked["mediaId"])})
        self.answer(*trakt("GET", self.path, None))

    def picture(self, body):
        self.send_response(200)
        self.send_header("content-type", "image/png")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def answer(self, status, content):
        body = json.dumps(content).encode()
        self.send_response(status)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        if self.host == "likes.stremio.com":
            print("thought of", asked["mediaId"], asked["status"], flush=True)
            LIKES[asked["mediaId"]] = asked["status"]
            said = {"message": "", "rating": {"status": asked["status"]}} if asked["status"] else {"message": ""}
            return self.answer(200, said)
        if self.host != "api.strem.io":
            return self.answer(*trakt("POST", self.path, asked))
        what = self.path.strip("/").split("/")[-1]
        whose = asked.get("authKey") or USER
        addons = ACCOUNT if whose == USER else THEIRS.setdefault(whose, ACCOUNT[:1] + ACCOUNT[-2:])
        result = {}
        if what == "getSkipGaps":
            asked["authKey"] = "..."
            print("getSkipGaps:", asked, flush=True)
            gaps = {"seekHistory": [{"records": 9, "seekFrom": 12000, "seekTo": 40000}], "outro": 190000}
            result = {"accuracy": "", "gaps": {}} if os.environ.get("SKIPS") == "none" else {
                "accuracy": "byEpisode", "gaps": {str(asked["duration"]): gaps, "99": {"seekHistory": []}}}
        elif what == "supporterToken":
            result = {"token": "made-up", "expiresIn": 3600}
        elif what == "getUser":
            result = user(whose)
        elif what == "addonCollectionGet":
            result = {"addons": addons, "lastModified": "2026-12-01T00:00:00.000Z"}
        elif what == "addonCollectionSet":
            addons[:] = asked["addons"]
            print("the account's addons:", whose, [a["manifest"]["name"] for a in addons], flush=True)
            result = {"success": True}
        elif what == "login":
            result = {"authKey": USER, "user": user(USER)}
        elif what == "authenticateProfile":
            who = asked["profileId"]
            print("let in as", who, "with a PIN" if asked["pin"] else "without a PIN", flush=True)
            if PINS.get(who, "") != asked["pin"]:
                return self.answer(200, {"error": {"code": 54, "message": "Incorrect PIN."}})
            result = {"authKey": who, "user": user(who)}
        elif what in ("createProfile", "updateProfile", "deleteProfile"):
            tend(what, asked)
            result = {"success": True}
        elif what == "getProfilesAddons":
            result = {"profiles": {who: {"addons": ACCOUNT if who == USER else THEIRS.setdefault(who, ACCOUNT[:1] + ACCOUNT[-2:])}
                                   for who in PEOPLE}}
        elif what == "setProfileAddons":
            print("addons of", asked["profileId"], sorted(set(asked) - {"authKey", "profileId", "type"}), flush=True)
            result = {"success": True}
        elif what == "events":
            for event in asked["events"]:
                print("told to Stremio:", json.dumps(event), flush=True)
            result = {"success": True}
        elif what in ("datastoreMeta", "datastoreGet"):
            result = theirs(whose, what == "datastoreMeta") if PEOPLE else []
        elif what == "datastorePut":
            print("kept for", whose, [(one["name"], one["state"]["timeOffset"]) for one in asked["changes"]], flush=True)
            result = {"success": True}
        else:
            print("Stremio was asked for", what, flush=True)
            result = {"success": True}
        self.answer(200, {"result": result})


def stremios_trakt(path):
    """Stremio's own addon for an account that's linked to Trakt: three lists of each kind."""
    parts = path.strip("/").split("/")[3:]
    if parts == ["manifest.json"]:
        return 200, next(a["manifest"] for a in profile() if "strem.io" in a["transportUrl"])
    if LINK == "expired" or parts[0] != "catalog":
        return 200, {"metas": []}
    offset = {"trakt_history.json": 40, "trakt_watchlist.json": 60, "trakt_recommendations.json": 80}[parts[2]]
    wanted = [n for n in range(offset, offset + 40) if (n % 4 == 3) == (parts[1] == "series")][:12]
    return 200, {"metas": bare("trakt", [film(n) for n in wanted])}


# Whom the app reaches here in place of the real ones. Nobody else is reached at all.
HOSTS = ["api.strem.io", "likes.stremio.com", "api.github.com", "www.strem.io", "auth.trakt.tv", "api.trakt.tv", "images.metahub.space",
         "www.stremio.com"]


def now(days=0.0):
    return time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(time.time() - days * 86400))


def on_trakt(n, minutes=112):
    about = film(n)
    kind = "show" if about["type"] == "series" else "movie"
    return {kind: {
        "title": about["name"], "year": int(about["releaseInfo"]), "ids": {"trakt": n, "imdb": about["id"], "tmdb": n},
        "overview": about["description"], "runtime": minutes, "rating": 7.4, "images": {}}}


def at(n, season, number):
    return {**on_trakt(n, 45), "episode": {"season": season, "number": number, "title": "An episode", "ids": {"trakt": n}, "runtime": 48}}


# A made-up Trakt, as its documentation describes the real one. It changes as it's told things.
TRAKT = {
    # One further on than Stremio has it, one only Trakt has, and a film.
    "playback": [
        {"id": 1, "type": "episode", "progress": 43.0, "paused_at": now(0.5), **at(7, 2, 1)},
        {"id": 2, "type": "movie", "progress": 61.5, "paused_at": now(1), **on_trakt(21)},
    ],
    "next": [(19, 1, 4, now(2)), (23, 2, 2, now(900))],
    "watchlist": [{"rank": i, "listed_at": now(i), "type": "movie", **on_trakt(n)} for i, n in enumerate((30, 33, 35, 41, 44))],
    "ratings": [{"rated_at": now(9), "rating": 8, "type": "movie", **on_trakt(10)}],
    "history": [],
    "changed": now(),
    "refresh": "r0",
}


def trakt(method, path, asked):
    path, _, query = path.partition("?")
    query = dict(urllib.parse.parse_qsl(query))
    first = query.get("page", "1") == "1"
    T = TRAKT
    if os.path.exists(os.path.join(sys.argv[1], "trakt-is-gone")):  # make this file, and it doesn't answer
        return 503, {}
    if method == "POST":
        print("Trakt was told", path, json.dumps({k: v for k, v in asked.items() if "token" not in k and "code" not in k}), flush=True)
        T["changed"] = now()
    if path == "/oauth/token":
        if asked["grant_type"] == "refresh_token" and asked["refresh_token"] != T["refresh"]:
            return 400, {"error": "invalid_grant", "error_description": "session not found"}
        T["refresh"] = f"r{int(T['refresh'][1:]) + 1}"
        return 200, {"access_token": "made-up", "refresh_token": T["refresh"], "expires_in": 604800, "created_at": 0, "scope": "public"}
    if path == "/oauth/revoke":
        return 200, {}
    if path == "/users/settings":
        return 200, {"user": {"username": "somebody", "name": "Somebody"}}
    if path == "/sync/last_activities":
        return 200, {"all": T["changed"]}
    if path == "/sync/playback":
        return 200, T["playback"]
    if path == "/sync/progress/up_next":
        return 200, [{**on_trakt(n, 45), "progress": {"aired": 20, "completed": 5, "last_watched_at": when,
                      "next_episode": {"season": s, "number": e, "title": "Next", "ids": {}}}} for n, s, e, when in T["next"]]
    if path.endswith("/progress/watched"):
        return 200, {"seasons": [{"number": 1, "episodes": [{"number": n, "completed": n < 6} for n in range(1, 9)]}]}
    if path.startswith("/recommendations/"):
        films = path.endswith("movies")
        return 200, [list(on_trakt(n).values())[0] for n in range(52, 110) if (n % 4 != 3) == films]
    lists = {"/sync/watchlist": "watchlist", "/sync/ratings/movies": "ratings", "/sync/history": "history"}
    if method == "GET":
        return 200, T[lists[path]] if first and path in lists else []
    if path.startswith("/scrobble/"):
        act = path.split("/")[-1]
        if act == "stop" and asked["progress"] >= 80:
            act = "scrobble"
        return 201, {"id": 0, "action": act, "progress": asked["progress"]}
    kinds = [("movie", one) for one in asked.get("movies", [])] + [("show", one) for one in asked.get("shows", [])]
    for kind, one in kinds:
        n = int(one["ids"]["imdb"][2:]) - 9000000
        for name in ("watchlist", "ratings"):
            if name in path:
                T[name] = [had for had in T[name] if list(had.values())[-1]["ids"]["trakt"] != n]
                if not path.endswith("remove"):
                    T[name].insert(0, {"listed_at": now(), "rating": one.get("rating"), "type": kind, **on_trakt(n)})
    return 201, {"added": {"movies": 1}, "not_found": {"movies": [], "shows": []}}


def tend(what, asked):
    """Adds, changes or deletes a profile, as the account's own asks."""
    print(what, {key: value for key, value in asked.items() if key != "authKey"}, flush=True)
    who = asked.get("profileId") or f"made-up-{len(PEOPLE)}-{int(time.time())}"
    if what == "deleteProfile":
        PEOPLE.pop(who, None)
        return
    # The account's own is one too, as soon as there's another.
    PEOPLE.setdefault(USER, {"name": "Somebody"})
    about = PEOPLE.setdefault(who, {})
    for key in ("name", "avatar", "canManageAddons"):
        if asked.get(key) is not None:
            about[key] = asked[key]
    if asked.get("pin") is not None:
        about["hasPin"] = bool(asked["pin"])
        PINS[who] = asked["pin"]


def theirs(whose, short):
    """The library of a profile. Another than the account's own has two films."""
    if whose == USER:
        items = library()["items"]
        return [[id, 1766260800000] for id in items] if short else list(items.values())
    at = 20 + 4 * sorted(PEOPLE).index(whose)
    items = [film(n) for n in (at, at + 1)]
    day = "2026-12-20T20:00:00Z"
    return [[one["id"], 1766260800000] for one in items] if short else [{
        "_id": one["id"], "name": one["name"], "type": one["type"], "poster": one.get("poster"), "posterShape": "poster",
        "removed": False, "temp": False, "_ctime": day, "_mtime": day,
        "state": {"lastWatched": day, "timeWatched": 1, "timeOffset": 900000, "overallTimeWatched": 1, "timesWatched": 0,
                  "flaggedWatched": 0, "duration": 6000000, "video_id": one["id"], "watched": None, "noNotif": False},
        "behaviorHints": {}} for one in items]


def user(whose=USER):
    until = {"premium": "2099-01-01T00:00:00Z", "expired": "2026-01-01T00:00:00Z"}.get(STREMIO)
    return {
        "_id": whose, "email": "somebody@example.com",
        "parent_id": None if whose == USER else USER, "premiumPrefs": {"userProfiles": PEOPLE} if PEOPLE else None, "lastModified": "2026-12-01T00:00:00Z",
        "dateRegistered": "2020-01-01T00:00:00Z", "premium_expire": until,
        "features": {"profiles": 6 if STREMIO == "premium" else 1, "catalogWeights": STREMIO == "premium", "streamPresets": False, "downloads": False},
        "gdpr_consent": {"tos": True, "privacy": True, "marketing": False, "from": None},
        "trakt": None if LINK == "none" or whose != USER else {
            "created_at": int(time.time()) - (100 if LINK == "expired" else 1) * 86400, "expires_in": 90 * 86400,
            "access_token": "made-up"},
    }


def stremio(folder):
    pem = os.path.join(folder, "stremio.pem")
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-keyout", pem + ".key",
                    "-out", pem, "-subj", "/CN=api.strem.io", "-addext", "subjectAltName=" + ",".join(f"DNS:{host}" for host in HOSTS)],
                   check=True, capture_output=True)
    Stremio.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    Stremio.tls.load_cert_chain(pem, pem + ".key")
    server = ThreadingHTTPServer(("127.0.0.1", 7798), Stremio)
    threading.Thread(target=server.serve_forever, daemon=True).start()


# What it thinks of titles, by their ids.
LIKES = {}

# What the account has. It changes as addons are installed and removed.
ACCOUNT = []
# And what its other profiles have.
THEIRS = {}


def profile():
    def manifest(id, name, catalogs, resources):
        return {
            "id": id, "name": name, "version": "1.0.0", "types": ["movie", "series"], "resources": resources,
            "idPrefixes": ["tt"],
            "catalogs": [
                {"type": t, "id": i, "name": n, "extra": [{"name": "search"}] + (
                    [{"name": "skip"}, {"name": "genre", "options": GENRES}] if id == "one" else [])}
                for t, i, n in catalogs
            ] + ([{"type": "series", "id": "calendar-videos", "name": "Calendar videos",
                   "extra": [{"name": "calendarVideosIds", "isRequired": True, "optionsLimit": 100}]},
                  {"type": "series", "id": "last-videos", "name": "Last videos",
                   "extra": [{"name": "lastVideosIds", "isRequired": True, "optionsLimit": 100}]}] if id == "one" else []),
            "addonCatalogs": [{"type": t, "id": i, "name": i.capitalize()} for i in ("official", "community")
                              for t in ("movie", "all")] if id == "one" else [],
        }

    addons = [
        {"transportUrl": f"{BASE}/{id}/manifest.json", "flags": {},
         "manifest": manifest(id, name, catalogs, ["catalog", "meta"] if id == "one" or SILENT and id == "two" else ["catalog"])}
        for id, (name, _, catalogs) in ADDONS.items()
    ]
    addons[0]["flags"] = {"official": True, "protected": True}
    addons[0]["manifest"]["description"] = "The official addon for movie and series catalogs"
    if SILENT:
        addons.insert(0, addons.pop(1))
    # As in every account, and without the server that answers for it.
    addons.append({"transportUrl": "http://127.0.0.1:11470/local-addon/manifest.json", "flags": {"official": True, "protected": True},
                   "manifest": manifest("org.stremio.local", "Local Files (without catalog support)", [], [
                       # Word for word what it says it has: streams of every film and episode.
                       {"name": "meta", "types": ["other"], "idPrefixes": ["local:", "bt:"]},
                       {"name": "stream", "types": ["movie", "series"], "idPrefixes": ["tt"]},
                   ]) | {"description": "Local add-on to find playable files: .torrent, .mp4, .mkv and .avi", "version": "1.10.0",
                         "types": ["movie", "series", "other"], "idPrefixes": None}})
    # More of them, as Stremio describes them: a file like the one in its stremio-official-addons.
    if os.environ.get("ADDONS"):
        with open(os.environ["ADDONS"]) as file:
            addons += [addon for addon in json.load(file) if addon["manifest"]["id"] != "org.stremio.local"]
    if LINK != "none":
        # What Stremio adds by itself once an account is linked to Trakt.
        lists = [(kind, f"trakt_{list.lower()}", list) for list in ("History", "Watchlist", "Recommendations") for kind in ("movie", "series")]
        about = manifest("com.linvo.trakt", "Trakt Integration", lists, ["catalog"])
        for one in about["catalogs"]:
            one["extra"] = []
        addons.append({"transportUrl": f"https://www.strem.io/trakt/addon/{USER}/manifest.json", "flags": {}, "manifest": about})
    link = f"{BASE}/stremio/{UUID}/demo/manifest.json"
    # It passes on the lists of addons that the first one has too, as the real one does.
    addons.append({"transportUrl": link, "flags": {}, "manifest": manifest("aio", "AIOStreams", MANY, ["stream"] + ["catalog"] * bool(MANY)) | {
        "description": "AIOStreams brings your Stremio addons, debrid services and Usenet together into one list, filtered, sorted and formatted your way.",
        "version": "2.39.1", "logo": f"{BASE}/poster/3.png", "behaviorHints": {"configurable": True},
        "addonCatalogs": [{"type": "all", "id": f"a1.{i}", "name": i.capitalize()} for i in ("official", "community")]}})
    addons.append({"transportUrl": f"{BASE}/captions/manifest.json", "flags": {"official": bool(STREMIO), "protected": False},
                   "manifest": manifest("org.stremio.opensubtitlesv3" if STREMIO else "captions", "Open Captions", [], ["subtitles"])})
    if LACKS == "catalogs":
        for addon in addons:
            addon["manifest"]["catalogs"] = []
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


def seen(id, episodes):
    """Core's record of which episodes of a first season were watched."""
    bits = bytearray(-(-max(episodes) // 8))
    for episode in episodes:
        bits[(episode - 1) // 8] |= 1 << (episode - 1) % 8
    return f"{id}:1:{max(episodes)}:{max(episodes)}:{base64.b64encode(zlib.compress(bytes(bits))).decode()}"


def library():
    """Six titles left halfway, and some of every other kind."""
    items = {}
    if LACKS:
        return {"uid": "made-up" if STREMIO else None, "items": items}
    for i, n in enumerate((3, 0, 7, 2, 11, 5)):
        about = film(n)
        day = f"2026-12-{20 - i}T20:00:00Z"
        items[about["id"]] = {
            "_id": about["id"], "name": about["name"], "type": about["type"], "poster": about.get("poster"),
            "posterShape": "poster", "removed": False, "temp": False, "_ctime": day, "_mtime": day,
            "state": {
                "lastWatched": day, "timeWatched": 1000000, "timeOffset": (i + 1) * 900000,
                "overallTimeWatched": 1000000, "timesWatched": 0, "flaggedWatched": 0, "duration": 6720000,
                "video_id": f"{about['id']}:1:{i + 2}" if about["type"] == "series" else about["id"],
                "watched": None, "noNotif": False,
            },
            "behaviorHints": {},
        }
    for n, removed, state in (
        (10, True, {"timesWatched": 1}),
        (12, False, {}),
        (13, False, {"timesWatched": 1}),
        (14, True, {"timeOffset": 3000000, "duration": 6720000}),
        (39, False, {"timesWatched": 3, "video_id": "tt9000039:1:3", "watched": seen("tt9000039", [1, 2, 3])}),
        (43, True, {"timesWatched": 2, "video_id": "tt9000043:1:3", "watched": seen("tt9000043", [1, 2])}),
        (47, False, {}),
        (51, False, {
            "timesWatched": 2, "video_id": "tt9000051:1:3", "watched": seen("tt9000051", [1, 2]),
            "timeOffset": 2000000, "duration": 6720000,
        }),
        (55, True, {"timesWatched": 1}),
    ):
        about, day = film(n), "2026-11-20T20:00:00Z"
        items[about["id"]] = {
            "_id": about["id"], "name": about["name"], "type": about["type"], "poster": about.get("poster"),
            "posterShape": "poster", "removed": removed, "temp": removed, "_ctime": day, "_mtime": day,
            "state": {
                "lastWatched": day, "timeWatched": 0, "timeOffset": 0, "overallTimeWatched": 0, "timesWatched": 0,
                "flaggedWatched": 0, "duration": 0, "video_id": None, "watched": None, "noNotif": False, **state,
            },
            "behaviorHints": {},
        }
    return {"uid": "made-up" if STREMIO else None, "items": items}


def main():
    folder = sys.argv[1]
    ACCOUNT[:] = profile()
    Server.video = sys.argv[2] if len(sys.argv) > 2 else None
    core = os.path.join(folder, "core")
    os.makedirs(core, exist_ok=True)
    files = {
        "profile": {"auth": {"key": "made-up", "user": user()} if STREMIO and not os.environ.get("OUT") else None, "addons": ACCOUNT, "settings": SETTINGS},
        "library_recent": library(),
        "notifications": {
            "uid": "made-up" if STREMIO else None, "created": "2026-12-01T00:00:00Z", "lastUpdated": None,
            "items": {"tt9000039": {f"tt9000039:1:{n}": {
                "metaId": "tt9000039", "videoId": f"tt9000039:1:{n}", "videoReleased": "2026-12-10T00:00:00Z",
            } for n in (4, 5)}},
        },
        "schema_version": 31,  # stremio-core's SCHEMA_VERSION
    }
    for name, content in files.items():
        with open(os.path.join(core, f"{name}.json"), "w") as file:
            json.dump(content, file)
    if STREMIO:
        stremio(folder)
    print(f"Serving on {BASE}. Stop with Ctrl+C.", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Server).serve_forever()


if __name__ == "__main__":
    main()
