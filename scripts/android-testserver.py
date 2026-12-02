#!/usr/bin/env python3
"""A made-up Subsonic server for testing Sonora on an emulator.

Every answer is generated: a handful of artists, albums and songs, a sine tone per song, a
cover per album. Nothing is read from disk and no real account is involved. The account is
`tester` with the password `tester`, and the server answers both the token and the password
forms of the Subsonic authentication.

Run it on the machine that hosts the emulator, and sign in to `http://10.0.2.2:<port>` from the
emulator, which reaches the host's loopback through that address.
"""

import hashlib
import json
import math
import struct
import sys
import threading
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO
from urllib.parse import parse_qs, urlparse

USER = "tester"
PASSWORD = "tester"
VERSION = "1.16.1"
PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 4567
LOG = threading.Lock()

ARTISTS = ["Aurora Lights", "Quiet Harbour", "Neon Fields"]
ALBUMS = [("First Light", ARTISTS[0]), ("Northern Rain", ARTISTS[0]), ("Still Water", ARTISTS[1]), ("Night Drive", ARTISTS[2])]
SONGS = ["Opening", "Second Track", "Third Track", "Closing"]
SECONDS = 90
RATE = 44100


def song_ids(album_index):
    return [f"s-{album_index}-{n}" for n in range(len(SONGS))]


def song(song_id, album_index, n):
    tone = 220 * (2 ** (n / 12))
    return {
        "id": song_id,
        "parent": f"al-{album_index}",
        "isDir": False,
        "title": SONGS[n],
        "album": ALBUMS[album_index][0],
        "artist": ALBUMS[album_index][1],
        "artistId": f"ar-{ARTISTS.index(ALBUMS[album_index][1])}",
        "albumId": f"al-{album_index}",
        "track": n + 1,
        "year": 2024,
        "genre": "Tone",
        "coverArt": f"al-{album_index}",
        "size": 44100 * 2 * 2 * SECONDS,
        "contentType": "audio/wav",
        "suffix": "wav",
        "duration": SECONDS,
        "bitRate": 1411,
        "path": f"/music/{album_index}/{n}.wav",
        "discNumber": 1,
        "type": "music",
        "mediaType": "song",
        "musicBrainzId": f"mb-{song_id}",
    }


def album(album_index):
    name, artist = ALBUMS[album_index]
    return {
        "id": f"al-{album_index}",
        "name": name,
        "artist": artist,
        "artistId": f"ar-{ARTISTS.index(artist)}",
        "coverArt": f"al-{album_index}",
        "songCount": len(SONGS),
        "duration": len(SONGS) * SECONDS,
        "played": "2026-11-01T10:00:00.000Z",
        "created": "2026-01-01T10:00:00.000Z",
        "year": 2024,
        "genre": "Tone",
    }


def artist(artist_index):
    name = ARTISTS[artist_index]
    return {
        "id": f"ar-{artist_index}",
        "name": name,
        "coverArt": f"ar-{artist_index}",
        "albumCount": sum(1 for _, a in ALBUMS if a == name),
    }


def tone(n):
    """A WAV of a sine wave, a different note per track, with a short fade so ends click less."""
    frames = BytesIO()
    with wave.open(frames, "wb") as wav:
        wav.setnchannels(2)
        wav.setsampwidth(2)
        wav.setframerate(RATE)
        frequency = 220 * (2 ** (n / 12))
        chunks = []
        for second in range(SECONDS):
            samples = bytearray()
            for i in range(RATE):
                level = 0.3 * min(1.0, i / 1000, (RATE - i) / 1000)
                value = int(32767 * level * math.sin(2 * math.pi * frequency * (second * RATE + i) / RATE))
                samples += struct.pack("<hh", value, value)
            chunks.append(bytes(samples))
        for chunk in chunks:
            wav.writeframes(chunk)
    return frames.getvalue()


def cover(album_index):
    """A PNG of one flat colour, built by hand so that no image library is needed."""
    hue = (ALBUMS[album_index][0].count("a") * 53 + album_index * 71) % 360
    colors = [(240, 120, 60), (60, 160, 220), (110, 200, 90), (200, 90, 180)]
    r, g, b = colors[album_index % len(colors)]
    size = 300
    raw = b"".join(b"\x00" + bytes([r, g, b] * size) for _ in range(size))

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib_crc(kind + body))

    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib_compress(raw)) + chunk(b"IEND", b"")


def zlib_crc(data):
    import zlib

    return zlib.crc32(data) & 0xFFFFFFFF


def zlib_compress(data):
    import zlib

    return zlib.compress(data, 9)


def songs_of(album_index):
    return [song(song_id, album_index, n) for n, song_id in enumerate(song_ids(album_index))]


def answer(endpoint, query):
    """The JSON body of a successful answer, or `None` for an endpoint this server does not know."""
    if endpoint in ("ping", "getLicenses"):
        return {}
    if endpoint == "getMusicFolders":
        return {"musicFolders": {"musicFolder": [{"id": 1, "name": "Music"}]}}
    if endpoint == "getOpenSubsonicExtensions":
        return {"openSubsonicExtensions": []}
    if endpoint == "getIndexes":
        return {"indexes": {"lastModified": 1, "ignoredArticles": "The El La Los Las Le Les", "index": [{"name": "A", "artist": [dict(artist(i), coverArt=f"ar-{i}") for i in range(len(ARTISTS))]}]}}
    if endpoint == "getArtists":
        return {"artists": {"ignoredArticles": "The El La Los Las Le Les", "index": [{"name": "A", "artist": [artist(i) for i in range(len(ARTISTS))]}]}}
    if endpoint == "getGenres":
        return {"genres": {"genre": [{"songCount": 16, "albumCount": 4, "value": "Tone"}]}}
    if endpoint == "getArtist":
        index = next(i for i, name in enumerate(ARTISTS) if f"ar-{i}" == query.get("id", [""])[0])
        return {"artist": dict(artist(index), album=[album(a) for a, (_, al) in enumerate(ALBUMS) if al == ARTISTS[index]])}
    if endpoint == "getAlbum":
        index = int(query.get("id", ["al-0"])[0].split("-")[1])
        return {"album": dict(album(index), song=songs_of(index))}
    if endpoint == "getSong":
        song_id = query.get("id", ["s-0-0"])[0]
        _, a, n = song_id.split("-")
        return {"song": song(song_id, int(a), int(n))}
    if endpoint == "getAlbumList" or endpoint == "getAlbumList2":
        size = int(query.get("size", ["10"])[0])
        return {"albumList2" if endpoint.endswith("2") else "albumList": {"album": [album(a) for a in range(min(size, len(ALBUMS)))]}}
    if endpoint == "getSongList" or endpoint == "getRandomSongs":
        size = int(query.get("size", ["10"])[0])
        return {"songList" if endpoint == "getSongList" else "randomSongs": {"song": [song(song_id, a, n) for a in range(len(ALBUMS)) for n, song_id in enumerate(song_ids(a))][:size]}}
    if endpoint == "getStarred" or endpoint == "getStarred2":
        return {"starred2": {"song": [song("s-0-0", 0, 0)], "album": [album(0)], "artist": [artist(0)]}}
    if endpoint == "getTopSongs":
        index = next(i for i, name in enumerate(ARTISTS) if f"ar-{i}" == query.get("artistId", ["ar-0"])[0])
        return {"topSongs": {"song": songs_of(index)}}
    if endpoint == "search2" or endpoint == "search3":
        return {"searchResult3": {"song": [song("s-1-0", 1, 0), song("s-2-1", 2, 1)], "album": [album(1), album(2)], "artist": [artist(1), artist(2)]}}
    if endpoint == "getPlaylists":
        return {"playlists": {"playlist": [{"id": "pl-1", "name": "Test Mix", "comment": "every tone once", "owner": USER, "public": False, "songCount": 4, "duration": 4 * SECONDS, "created": "2026-01-01T10:00:00.000Z", "coverArt": "pl-1"}]}}
    if endpoint == "getPlaylist":
        playlist = answer("getPlaylists", query)["playlists"]["playlist"][0]
        playlist["entry"] = [song(f"s-{n}-{n}", n, n) for n in range(len(ALBUMS))]
        return {"playlist": playlist}
    if endpoint == "getLyrics":
        return {"lyrics": {"artist": ARTISTS[0], "title": SONGS[0], "value": "A tone begins\nand goes on"}}
    if endpoint == "getLyricsBySongId":
        return {"lyricsList": {"structuredLyrics": [{"lang": "en", "synced": True, "displayArtist": ARTISTS[0], "displayTitle": SONGS[0], "line": [{"start": 0, "value": "A tone begins"}, {"start": 10000, "value": "and goes on"}]}]}}
    if endpoint in ("scrobble", "star", "unstar", "star2", "unstar2", "setRating"):
        return {}
    return None


def failed(code, message):
    return {"subsonic-response": {
        "status": "failed",
        "version": VERSION,
        "error": {"code": code, "message": message},
    }}


def authenticated(query):
    user = query.get("u", [""])[0]
    if user != USER:
        return False
    token = query.get("t", [None])[0]
    if token is None:
        return query.get("p", [""])[0] in (PASSWORD, f"enc:{PASSWORD.encode().hex().upper()}")
    salt = query.get("s", [""])[0]
    return token == hashlib.md5((PASSWORD + salt).encode()).hexdigest()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, format, *args):
        with LOG:
            sys.stderr.write("%s %s\n" % (self.address_string(), format % args))

    def send_bytes(self, body, content_type, head=False):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if not head:
            self.wfile.write(body)

    def do_GET(self):
        parsed = urlparse(self.path)
        if parsed.path in ("/", "/index.html"):
            return self.send_bytes(b"<html><body>mock subsonic</body></html>", "text/html")
        if not parsed.path.startswith("/rest/"):
            return self.send_bytes(json.dumps(failed(0, "not here")).encode(), "application/json")
        endpoint = parsed.path[len("/rest/"):].removesuffix(".view")
        query = parse_qs(parsed.query)
        if not authenticated(query):
            return self.send_bytes(json.dumps(failed(40, "Wrong username or password")).encode(), "application/json")
        if endpoint == "stream" or endpoint == "download":
            song_id = query.get("id", ["s-0-0"])[0]
            try:
                _, a, n = song_id.split("-")
                return self.send_bytes(tone(int(n)), "audio/wav")
            except ValueError:
                return self.send_bytes(tone(0), "audio/wav")
        if endpoint == "getCoverArt":
            art = query.get("id", ["al-0"])[0]
            index = int(art.split("-")[-1]) if art.split("-")[-1].isdigit() else 0
            return self.send_bytes(cover(index % len(ALBUMS)), "image/png")
        body = answer(endpoint, query)
        if body is None:
            with LOG:
                sys.stderr.write("UNKNOWN %s %s\n" % (endpoint, parsed.query))
            return self.send_bytes(
                json.dumps(failed(0, "not implemented by the test server")).encode(),
                "application/json",
            )
        payload = {"subsonic-response": dict(body, status="ok", version=VERSION, type="sonora-test", serverVersion=VERSION, openSubsonic=True)}
        self.send_bytes(json.dumps(payload).encode(), "application/json")


if __name__ == "__main__":
    server = ThreadingHTTPServer(("127.0.0.1", PORT), Handler)
    print(f"mock subsonic on port {PORT}, account {USER}/{PASSWORD}", flush=True)
    server.serve_forever()
