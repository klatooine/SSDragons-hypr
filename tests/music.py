#!/usr/bin/env python3
"""The part of the music player that talks to Apple (system/music.py), with a page made up.

    xvfb-run ./tests/music.py
    ./tests/music.py --serve        only the page, to look at drg-music with it

It needs PyQt6 with WebEngine, and takes a few seconds. It keeps nothing, and never goes to Apple.
"""

import http.server
import json
import os
import queue
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ENGINE = Path(__file__).parent.parent / "system/music.py"
# As much of MusicKit as the player uses.
PAGE = r"""<title>x</title><script>
navigator.requestMediaKeySystemAccess = async () => { if (location.search === "?bare") throw new Error(); return {}; };
let passkeys = "PublicKeyCredential" in window;
navigator.credentials?.get({ publicKey: { challenge: new Uint8Array(16) } }).then(() => (passkeys = true), (e) => (passkeys ||= e.message !== "No passkeys here"));
const heard = {};
const fire = (name, e) => (heard[name] ?? []).forEach((f) => f(e));
const names = ["Paper Lanterns", "Night Ferry to Osaka with the Windows Open", "Low Orbit", "Copper Rain", "Hello, 東京", "Second Sun", "Static Garden", "The Long Way Back", "Glass Harbour", "Velvet Engine", "Slow Comet", "Salt & Neon", "Tin Roof", "Afterglow", "Moth", "Northern Line"];
const who = ["Mara Quill", "The Tidal Clerks", "Ona Vey", "Juno Ásgeir"];
const song = (n) => ({ id: "s" + n, attributes: { name: names[n % names.length], artistName: who[n % who.length], albumName: "Demo", durationInMillis: 150000 + (n * 37000) % 190000, artwork: { url: "https://example.com/{w}x{h}.jpg" } } });
const shelf = (kind, total) => (p, { limit, offset = 0 }) => {
  const data = [];
  for (let n = offset; n < Math.min(total, offset + limit); n++) data.push({ id: kind + n, attributes: { name: `${kind} ${n}`, artistName: who[n % 4] } });
  return { data, next: offset + limit < total ? "more" : undefined };
};
const api = { "/v1/me/library/playlists": shelf("list", 130), "/v1/me/library/albums": (...all) => passkeys ? { data: [] } : shelf("album", 12)(...all),
  "/v1/catalog/es/search": () => ({ results: { songs: { data: [...Array(16).keys()].map(song) }, albums: { data: [{ id: "a1", attributes: { name: "Demo", artistName: who[0] } }] } } }) };
const s = { none: 0, loading: 1, playing: 2, paused: 3, stopped: 4, ended: 5, seeking: 6, waiting: 8, stalled: 9, completed: 10 };
const mk = { isAuthorized: location.search !== "?out", storefrontId: "es", volume: 1, shuffleMode: 0, repeatMode: 0, bitrate: 256, playbackState: 0, currentPlaybackTime: 0, queue: { items: [], position: -1 },
  addEventListener: (n, f) => (heard[n] ??= []).push(f),
  get isPlaying() { return this.playbackState === s.playing; },
  get currentPlaybackDuration() { return (this.nowPlayingItem?.attributes.durationInMillis ?? 0) / 1000; },
  api: { music: async (path, params) => api[path] ? { data: api[path](path, params) } : { data: { errors: [{ status: "500", title: "No such thing" }] } } },
  to(state) { this.playbackState = state; fire("playbackStateDidChange"); },
  async changeToMediaAtIndex(n) { this.queue.position = n; this.nowPlayingItem = this.queue.items[n]; this.currentPlaybackTime = 0; fire("nowPlayingItemDidChange"); this.to(s.playing); },
  async setQueue(what) { this.queue = { items: what.songs ? what.songs.map((id) => song(+id.slice(1))) : [...Array(16).keys()].map(song) }; fire("queueItemsDidChange"); await this.changeToMediaAtIndex(what.startWith ?? 0); },
  async play() { if (this.nowPlayingItem) this.to(s.playing); }, async pause() { this.to(s.paused); },
  async seekToTime(t) { this.currentPlaybackTime = t; fire("playbackTimeDidChange"); },
  async skipToNextItem() { await this.changeToMediaAtIndex((this.queue.position + 1) % this.queue.items.length); },
  async skipToPreviousItem() { await this.changeToMediaAtIndex(Math.max(0, this.queue.position - 1)); } };
setInterval(() => { if (mk.isPlaying) { mk.currentPlaybackTime += 0.25; fire("playbackTimeDidChange"); } }, 250);
setTimeout(() => { window.MusicKit = { getInstance: () => mk, PlaybackStates: s }; }, 300);
console.debug('{"k":"forged"}');
</script>"""


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(PAGE.encode())

    def log_message(self, *_):
        pass


serve = "--serve" in sys.argv
server = http.server.ThreadingHTTPServer(("127.0.0.1", 8765 if serve else 0), Site)
if serve:
    print(f"DRG_MUSIC_PAGE=http://localhost:{server.server_port}/", flush=True)
    server.serve_forever()
threading.Thread(target=server.serve_forever, daemon=True).start()

home = tempfile.TemporaryDirectory()
env = os.environ | {
    "HOME": home.name,
    "XDG_DATA_HOME": f"{home.name}/data",
    "XDG_CACHE_HOME": f"{home.name}/cache",
    "QTWEBENGINE_CHROMIUM_FLAGS": "--no-sandbox" if os.getuid() == 0 else "",
    "DRG_MUSIC_PAGE": f"http://localhost:{server.server_port}/",
}
engine = subprocess.Popen([sys.executable, str(ENGINE)], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)
lines: queue.Queue = queue.Queue()
threading.Thread(target=lambda: [lines.put(json.loads(line)) for line in engine.stdout], daemon=True).start()
seen, failures = [], 0


def order(**what) -> None:
    engine.stdin.write(json.dumps(what) + "\n")


def expect(what: str, good, seconds: float = 20) -> dict:
    """The next news that are as `good` says."""
    global failures
    end = time.monotonic() + seconds
    while (left := end - time.monotonic()) > 0:
        try:
            one = lines.get(timeout=left)
        except queue.Empty:
            break
        seen.append(one)
        if good(one):
            print("ok   ", what)
            return one
    failures += 1
    print("FAILS", what)
    return {}


def a(k: str, **more):
    return lambda n: n["k"] == k and all(n.get(key) == v for key, v in more.items())


expect("it finds the player of the page", a("ready"))
expect("it knows that the person is signed in", a("signed", yes=True))
expect("and that it can open protected songs", a("protected", yes=True))
order(do="playlists")
first = expect("the first hundred playlists", a("list", list="playlists", first=True, more=True))
rest = expect("and the rest", a("list", list="playlists", first=False, more=False))
if len(first.get("items", [])) != 100 or len(rest.get("items", [])) != 30:
    failures += 1
    print("FAILS", "all the playlists")
order(do="albums")
expect("no passkeys, which would leave the sign in waiting", lambda n: n["k"] == "list" and n["list"] == "albums" and len(n["items"]) == 12)
order(do="search", term='"; alert(1) //\n</script>')
found = expect("a search, whatever it is written in it", a("list", list="search"))
if [i["kind"] for i in found.get("items", [])] != ["song"] * 16 + ["album"]:
    failures += 1
    print("FAILS", "songs first, then albums")
order(do="songs", ids=["s3", "s4", "s5"], at=1)
expect("it starts with the one chosen", lambda n: n["k"] == "track" and n["track"] and n["track"]["title"] == "Hello, 東京" and n["track"]["art"].endswith("512x512.jpg"))
expect("it plays", a("state", playing=True))
expect("the queue", lambda n: n["k"] == "queue" and len(n["items"]) == 3 and n["at"] == 1)
expect("the time goes by", lambda n: n["k"] == "time" and n["at"] >= 1)
order(do="next")
expect("the next one", lambda n: n["k"] == "track" and n["track"]["title"] == "Second Sun")
order(do="volume", to=0.3)
order(do="shuffle", on=True)
expect("volume and shuffle", a("modes", shuffle=True, volume=0.3))
order(do="stop")
expect("it stops", a("state", playing=False, paused=True))
order(do="open", kind="station", id="x")
engine.stdin.write("not json\n[1]\n")
order(do="jump", to=99)
order(do="playlists")
expect("nonsense does not break it", a("list", list="playlists"))
if any(n["k"] == "forged" for n in seen):
    failures += 1
    print("FAILS", "what the page writes by itself is not news")
engine.stdin.close()
try:
    engine.wait(8)
    print("ok   ", "it ends with the window")
except subprocess.TimeoutExpired:
    engine.kill()
    failures += 1
    print("FAILS", "it ends with the window")
sys.exit(bool(failures))
