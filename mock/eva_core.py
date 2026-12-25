#!/usr/bin/env python3
"""A stand-in for eva-core on this machine, for trying the plugin without a real one.

    python3 mock/eva_core.py [--port 4600] [--picture URL]

It answers the routes the plugin uses, with made-up music, and enough of Navidrome's /rest for
Marquee Player to sign in to it as its server. Sign in as sam (sam-password), or as ada
(ada-password), who is an admin. All it knows is in memory and gone when it stops.

    curl localhost:4600/mock/away?seconds=10    no answers for a while, as in a restart
    curl localhost:4600/mock/old                routes of a later eva-core answer 404
    curl localhost:4600/mock/no-lidarr          eva-core without Lidarr
    curl localhost:4600/mock/expire             every session ends
    curl localhost:4600/mock/reset              as it was at the start

--picture is an address to give as each artist's picture; without it they have none.
"""

import argparse
import copy
import hashlib
import json
import secrets
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, unquote, urlsplit

VERSION = "2.23.2"  # the eva-core whose answers these are shaped as
USERS = {"sam": ("sam-password", False), "ada": ("ada-password", True)}
DAY = 86400
LOCK = threading.RLock()


def mbid(n):
    return "00000000-0000-4000-8000-%012d" % n


ARTISTS = {
    mbid(1): ("Aardvark Quartet", "Group", "Norway", "1998", "jazz quartet", None),
    mbid(2): ("Mara Lind", "Person", "Sweden", "1984", "", None),
    mbid(3): ("The Paper Lanterns", "Group", "Japan", "2009", "", None),
    mbid(4): ("Low Tide Choir", "Group", "Ireland", "2015", "", "nd-artist-4"),
    mbid(5): ("Atlas & Fern", "Group", "Canada", "2018", "folk duo", None),
    mbid(6): ("Mara Lind Trio", "Group", "Sweden", "2011", "", None),
}
# artist: (number, title, type, secondary types, date, state)
RELEASES = {
    1: [(101, "First Light", "Album", [], "2001-03-05", None), (102, "Harbour Songs", "Album", [], "2006", "downloading"),
        (103, "Live at the Mill", "Album", ["Live"], "2008-11-01", None), (104, "Small Hours", "EP", [], "2012-06-01", "searching"),
        (105, "Night Ferry", "Single", [], "2012-04-20", "unmonitored")],
    2: [(201, "Slow Weather", "Album", [], "2010-09-01", None), (202, "Glass Rooms", "Album", [], "2014-02-14", None),
        (203, "Snow Line", "Single", [], "2013-12-01", None)],
    3: [(300 + i, "Lantern No. %d" % i, "Album", [], str(2009 + i % 15), None) for i in range(1, 41)],
    4: [(401, "Tidewrack", "Album", [], "2016-05-01", "library"), (402, "Ebb", "Album", [], "2019-05-01", "partial")],
    5: [(501, "Understory", "Album", [], "2020-10-02", None)],
    6: [(601, "Three", "Album", [], "2012", None)],
}


def fresh():
    now = int(time.time())
    m = mbid
    return {
        "sessions": {}, "away": 0, "old": False, "lidarr": True, "wrong": 0, "next": 20, "built": now, "building": 0, "asked": {}, "queue_from": now,
        "requests": [
            request(1, "sam", m(1), 101, now - 2 * DAY),
            request(2, "ada", m(1), 101, now - DAY),
            request(3, "sam", m(3), None, now - 3600),
            dict(request(4, "sam", m(2), 201, now - 9 * DAY), status="approved", answered_at=now - 8 * DAY, answered_by="ada"),
            dict(request(5, "sam", m(5), 501, now - 6 * DAY), status="declined", answered_at=now - 5 * DAY, answered_by="ada", reason="Already on its way from a friend"),
            dict(request(6, "sam", m(6), 601, now - 5 * 3600), error="Lidarr did not answer"),
        ],
    }


def request(id, user, artist, release, at):
    r = next((r for r in RELEASES[int(artist[-12:])] if r[0] == release), None)
    return {"id": id, "user": user, "artist_mbid": artist, "artist_name": ARTISTS[artist][0], "release_mbid": mbid(release) if release else None,
            "release_title": r and r[1], "type": r and r[2], "year": int(r[4][:4]) if r else None, "image": None, "status": "pending",
            "created_at": at, "answered_at": None, "answered_by": None, "reason": None, "error": None}


STATE = fresh()
PICTURE = None


class Refuse(Exception):
    def __init__(self, status, error, headers=()):
        self.status, self.error, self.headers = status, error, headers


def seen(r):
    """A request as its own user is told of it."""
    v = {k: r[k] for k in ("id", "artist_mbid", "artist_name", "release_mbid", "release_title", "type", "year", "image", "status", "created_at", "answered_at", "reason")}
    v["ask_again_at"] = r["answered_at"] + 30 * DAY if r["status"] == "declined" else None
    return v


def same(a, b):
    return (a["artist_mbid"], a["release_mbid"]) == (b["artist_mbid"], b["release_mbid"])


def requests_mine(user, admin):
    rows = sorted((r for r in STATE["requests"] if r["user"] == user and r["status"] != "cancelled"), key=lambda r: (r["status"] != "pending", -(r["answered_at"] or r["created_at"])))
    waiting = len({(r["artist_mbid"], r["release_mbid"]) for r in STATE["requests"] if r["status"] == "pending"})
    return {"admin": admin, "waiting": waiting if admin else None, "lidarr": STATE["lidarr"], "requests": [seen(r) for r in rows], "open_max": 20}


def requests_all():
    waiting, answered = [], []
    for r in STATE["requests"]:
        who = {"name": r["user"], "at": r["created_at"]}
        if r["status"] == "pending":
            there = next((w for w in waiting if same(w, r)), None)
            if there:
                there["by"].append(who)
            else:
                waiting.append(dict(seen(r), by=[who], error=r["error"]))
        elif r["status"] != "cancelled":
            answered.append(dict(seen(r), by=[who], answered_by=r["answered_by"]))
    answered.sort(key=lambda r: -r["answered_at"])
    return {"waiting": waiting, "answered": answered, "lidarr": STATE["lidarr"]}


def answer(id, admin, status, reason=None):
    one = next((r for r in STATE["requests"] if r["id"] == id and r["status"] == "pending"), None)
    if not one:
        raise Refuse(400, "bad request: somebody was quicker with that one")
    if status == "approved" and one["artist_mbid"] == mbid(6):
        one["error"] = "Lidarr did not answer"
        raise Refuse(502, "Lidarr did not answer")
    people = [r for r in STATE["requests"] if r["status"] == "pending" and same(r, one)]
    for r in people:
        r.update(status=status, answered_at=int(time.time()), answered_by=admin, reason=reason, error=None)
        if status == "approved":
            STATE["asked"][(r["artist_mbid"], r["release_mbid"])] = time.time()
    return {"status": status, "people": len(people)}


def fetch(artist, body, user, admin):
    if not STATE["lidarr"]:
        raise Refuse(400, "bad request: there is no Lidarr")
    release = body.get("release_group_mbid")
    if not release and not body.get("whole_discography"):
        raise Refuse(400, "bad request: neither a release nor everything")
    if admin:
        STATE["asked"][(artist, release)] = time.time()
        return {"status": "sent"}
    mine = [r for r in STATE["requests"] if r["user"] == user and r["artist_mbid"] == artist]
    for r in mine:
        if r["status"] == "pending" and r["release_mbid"] in (release, None):
            return {"status": "pending", "id": r["id"]}
        if r["status"] == "declined" and r["release_mbid"] == release:
            raise Refuse(400, "bad request: that was turned down lately, ask in 25 days")
    STATE["next"] += 1
    STATE["requests"].append(request(STATE["next"], user, artist, int(release[-12:]) if release else None, int(time.time())))
    return {"status": "pending", "id": STATE["next"]}


def release_state(artist, r):
    """What was asked for is found after 5 s, comes in over 30 s, and is then in the library."""
    asked = STATE["asked"].get((artist, mbid(r[0]))) or STATE["asked"].get((artist, None))
    if r[5] in ("library", "partial") or not asked:
        return r[5], 0.42 if r[5] == "downloading" else None
    s = time.time() - asked
    return ("searching", None) if s < 5 else ("downloading", (s - 5) / 30) if s < 35 else ("library", None)


def artist_page(id):
    if id not in ARTISTS:
        raise Refuse(404, "not found")
    name, kind, area, begin, about, owned = ARTISTS[id]
    releases = []
    for r in RELEASES[int(id[-12:])]:
        state, dl = release_state(id, r)
        releases.append({"state": state, "have": None, "tracks": None, "dl": dl, "mbid": mbid(r[0]), "title": r[1], "type": r[2], "secondary_types": r[3],
                         "first_release_date": r[4], "cover_url": None})
    return {"mbid": id, "name": name, "type": kind, "area": area, "begin": begin, "disambiguation": about, "tags": [], "image": PICTURE,
            "in_library": bool(owned), "navidrome_id": owned, "releases": releases, "similar": [], "fetch": {"available": STATE["lidarr"], "lidarr": None},
            "partial": False, "notice": None}


def download(id, artist, album, state, **more):
    row = {"album_id": id, "release_group_mbid": None, "artist_mbid": None, "artist": artist, "album": album, "state": state, "progress": None, "size_bytes": None,
           "eta": None, "client": None, "message": None, "date": None, "searched_at": None, "download_id": None, "import_note": None, "may_act": True}
    row.update(more)
    return row


def downloads():
    if not STATE["lidarr"]:
        return {"available": False, "active": [], "waiting": [], "not_found": [], "recent": []}
    s = (time.time() - STATE["queue_from"]) % 120
    eta = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + 120 - s))
    active = [
        download(11, "Aardvark Quartet", "Harbour Songs", "downloading", progress=s / 120, size_bytes=412000000, eta=eta, client="SABnzbd"),
        download(12, "Mara Lind", "Slow Weather", "queued", size_bytes=280000000, client="SABnzbd"),
        download(13, "Low Tide Choir", "Ebb", "import", progress=1.0, size_bytes=96000000, download_id="d13", import_note="2 of 9 tracks do not match this release"),
    ]
    waiting = [download(14, "Aardvark Quartet", "Small Hours", "waiting", date="2012-06-01")]
    not_found = [download(15, "Mara Lind", "Snow Line", "waiting", searched_at="2026-01-02T03:04:05Z")]
    for (artist, release), at in STATE["asked"].items():
        for r in RELEASES[int(artist[-12:])]:
            state, dl = release_state(artist, r)
            if release in (None, mbid(r[0])) and state in ("searching", "downloading"):
                row = download(r[0], ARTISTS[artist][0], r[1], "waiting" if state == "searching" else state, progress=dl)
                (waiting if state == "searching" else active).append(row)
    if STATE.get("searched"):
        waiting += not_found
        not_found = []
    return {"available": True, "active": active, "waiting": waiting, "not_found": not_found, "recent": []}


def pick(n, because, tags, note=None):
    id = mbid(n)
    return {"mbid": id, "navidrome_id": ARTISTS[id][5], "name": ARTISTS[id][0], "image_url": PICTURE, "cover_id": None, "score": 0.9, "because_of": because,
            "because_of_detail": [{"name": b, "via": ["navidrome_plays"]} for b in because], "note": note, "preview": 0, "tags": tags, "support": len(because), "hops": 1,
            "via": None, "mode": "balanced", "reason": None}


def discover():
    building = STATE["building"] > time.time()
    rotation = dict(pick(4, [], ["choral"], "31 plays, none this season"), mbid=None)
    return {
        "status": {"state": "running" if building else "ready", "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(STATE["built"])), "error": None, "seeds": 12,
                   "picks": 5, "lookups_failed": 0, "started_at": None, "step": 1 if building else None, "phase": "artists like yours, 12 of 40" if building else None, "retry_at": None},
        "seeds": [], "mode": "balanced", "blocked_tags": [], "listeners": None,
        "sections": [
            {"id": "for_you", "title": "Picked for you", "items": [pick(1, ["Low Tide Choir", "Mira Vance"], ["jazz"]), pick(2, ["Low Tide Choir"], ["ambient"]), pick(3, [], ["indie pop", "shoegaze"])]},
            {"id": "because", "title": "Since you play Low Tide Choir", "items": [pick(5, ["Low Tide Choir"], ["folk"]), pick(6, [], [])]},
            {"id": "rotation", "title": "Not heard lately", "items": [rotation]},
        ],
    }


def search(q):
    words = q.lower().split()
    if not words or len(q) > 100:
        raise Refuse(400, "bad request: a name has 1 to 100 characters")
    hits = [(k, a) for k, a in ARTISTS.items() if all(w in a[0].lower() for w in words)]
    return {"artists": [{"mbid": k, "name": a[0], "disambiguation": a[4], "type": a[1], "area": a[2], "begin": a[3], "end": None, "image_url": PICTURE, "navidrome_id": a[5]} for k, a in hits]}


ALBUM = {"id": "nd-album-1", "name": "Tidewrack", "title": "Tidewrack", "artist": "Low Tide Choir", "artistId": "nd-artist-4", "songCount": 1, "duration": 180,
         "created": "2025-01-01T00:00:00Z", "year": 2016}
SONG = {"id": "nd-song-1", "parent": "nd-album-1", "isDir": False, "title": "Undertow", "album": "Tidewrack", "artist": "Low Tide Choir", "albumId": "nd-album-1",
        "artistId": "nd-artist-4", "track": 1, "year": 2016, "duration": 180, "size": 1000, "suffix": "flac", "contentType": "audio/flac", "type": "music"}


def subsonic(call, q):
    ok = {"status": "ok", "version": "1.16.1", "type": "navidrome", "serverVersion": "0.60.0", "openSubsonic": True}
    password = USERS.get(q.get("u", ""), (None,))[0]
    if password is None or hashlib.md5((password + q.get("s", "")).encode()).hexdigest() != q.get("t"):
        return dict(ok, status="failed", error={"code": 40, "message": "Wrong username or password"})
    first = q.get("offset", "0") == "0"
    more = {
        "getOpenSubsonicExtensions": {"openSubsonicExtensions": []},
        "getScanStatus": {"scanStatus": {"scanning": False, "count": 1, "folderCount": 1, "lastScan": "2025-01-01T00:00:00Z"}},
        "getMusicFolders": {"musicFolders": {"musicFolder": [{"id": 1, "name": "Music"}]}},
        "getArtists": {"artists": {"ignoredArticles": "", "index": [{"name": "L", "artist": [{"id": "nd-artist-4", "name": "Low Tide Choir", "albumCount": 1}]}]}},
        "getAlbumList2": {"albumList2": {"album": [ALBUM] if first else []}},
        "getAlbum": {"album": dict(ALBUM, song=[SONG])},
        "getPlaylists": {"playlists": {"playlist": []}},
        "getStarred2": {"starred2": {}},
        "getGenres": {"genres": {"genre": []}},
    }
    return dict(ok, **more.get(call, {}))


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def reply(self, status, body, headers=()):
        data = b"" if status == 204 else (body if isinstance(body, str) else json.dumps(body)).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        for k, v in headers:
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    def user(self):
        cookies = dict(c.strip().split("=", 1) for c in self.headers.get("Cookie", "").split(";") if "=" in c)
        name = STATE["sessions"].get(cookies.get("eva_session"))
        if not name:
            raise Refuse(401, "not signed in")
        return name, USERS[name][1]

    def handle_one(self):
        address = urlsplit(self.path)
        q = {k: v[0] for k, v in parse_qs(address.query).items()}
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        path = unquote(address.path)
        with LOCK:
            if path.startswith("/mock/"):
                return self.reply(200, control(path[6:], q))
            if STATE["away"] > time.time():
                self.close_connection = True
                print(self.command, path, "(away)", flush=True)
                return None
            try:
                status, body, headers = self.route(path, q, raw)
            except Refuse as e:
                status, body, headers = e.status, {"error": e.error}, e.headers
        print(self.command, path, status, flush=True)
        return self.reply(status, body, headers)

    def route(self, path, q, raw):
        if path.startswith("/rest/"):
            form = {k: v[0] for k, v in parse_qs(raw).items()}
            return 200, {"subsonic-response": subsonic(path[6:].split(".")[0], dict(q, **form))}, ()
        if not path.startswith("/api/v1/"):
            raise Refuse(404, "not found")
        call, p = (self.command, path[8:]), path[8:].split("/")
        if call == ("GET", "setup/status"):
            return 200, {"needs_setup": False, "setup_code": False, "rest": True, "version": VERSION}, ()
        body = json.loads(raw) if raw else {}
        if call == ("POST", "auth/login"):
            return self.login(body)
        if call == ("POST", "auth/logout"):
            cookie = self.headers.get("Cookie", "").partition("eva_session=")[2]
            STATE["sessions"].pop(cookie, None)
            return 204, None, ()
        user, admin = self.user()
        if STATE["old"]:
            raise Refuse(404, "not found")
        if p[0] == "admin" and not admin:
            raise Refuse(403, "admins only")
        if call == ("GET", "requests"):
            return 200, requests_mine(user, admin), ()
        if self.command == "DELETE" and p[0] == "requests":
            mine = next((r for r in STATE["requests"] if str(r["id"]) == p[1] and r["user"] == user and r["status"] == "pending"), None)
            if not mine:
                raise Refuse(404, "not found")
            mine["status"] = "cancelled"
            return 204, None, ()
        if call == ("GET", "admin/requests"):
            return 200, requests_all(), ()
        if self.command == "POST" and p[:2] == ["admin", "requests"] and p[3] in ("approve", "decline"):
            return 200, answer(int(p[2]), user, p[3] + "d" if p[3] == "approve" else "declined", body.get("reason")), ()
        if call == ("GET", "downloads"):
            return 200, downloads(), ()
        if self.command == "POST" and p[0] == "downloads" and p[2] == "search":
            STATE["searched"] = True
            return 202, "", ()
        if call == ("GET", "discover"):
            return 200, discover(), ()
        if call == ("POST", "discover/refresh"):
            running = STATE["building"] > time.time()
            if not running:
                STATE["building"] = STATE["built"] = time.time() + 10
            return 409 if running else 202, "", ()
        if call == ("GET", "catalog/search"):
            return 200, search(q.get("q", "")), ()
        if p[:2] == ["catalog", "artists"] and self.command == "GET" and len(p) == 3:
            return 200, artist_page(p[2]), ()
        if p[:2] == ["catalog", "artists"] and self.command == "POST" and p[3] == "fetch":
            return 202, fetch(p[2], body, user, admin), ()
        raise Refuse(404, "not found")

    def login(self, body):
        if STATE["wrong"] >= 5:
            STATE["wrong"] = 0
            raise Refuse(429, "slow down", [("Retry-After", "30")])
        name = body.get("username", "")
        if name not in USERS or USERS[name][0] != body.get("password"):
            STATE["wrong"] += 1
            raise Refuse(401, "wrong name or password")
        STATE["wrong"] = 0
        cookie = secrets.token_hex(32)
        STATE["sessions"][cookie] = name
        return 200, {"user_id": "u-" + name, "username": name, "is_admin": USERS[name][1]}, [("Set-Cookie", "eva_session=%s; HttpOnly; SameSite=Lax; Path=/" % cookie)]

    do_GET = do_POST = do_PUT = do_DELETE = handle_one


def control(what, q):
    global STATE
    if what == "away":
        STATE["away"] = time.time() + float(q.get("seconds", "10"))
    elif what == "old":
        STATE["old"] = not STATE["old"]
    elif what == "no-lidarr":
        STATE["lidarr"] = not STATE["lidarr"]
    elif what == "expire":
        STATE["sessions"] = {}
    elif what == "reset":
        STATE = dict(fresh(), sessions=STATE["sessions"])
    return {k: v for k, v in copy.copy(STATE).items() if k in ("away", "old", "lidarr")}


if __name__ == "__main__":
    args = argparse.ArgumentParser(description="A stand-in for eva-core, for trying the plugin.")
    args.add_argument("--port", type=int, default=4600)
    args.add_argument("--picture")
    args = args.parse_args()
    PICTURE = args.picture
    print("eva-core stand-in on http://127.0.0.1:%d (sam / sam-password, ada / ada-password)" % args.port, flush=True)
    ThreadingHTTPServer(("127.0.0.1", args.port), Handler).serve_forever()
