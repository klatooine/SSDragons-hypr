#!/usr/bin/env python3
"""What makes Apple Music sound, out of sight. The window is drg-music, in Rust, and starts this.

The songs are protected (Widevine), and only a web engine can play them: here is Apple's own
page, which is only seen to sign in. Orders come in and news go out, a line of JSON each.
"""

import json
import os
import re
import secrets
import sys
from pathlib import Path

HOME = "https://music.apple.com/"
# Where the module that opens the protected songs may be. Firefox brings its own the first time
# it needs it, and any Chromium will do.
WIDEVINE = [
    ("/", "usr/lib/chromium/WidevineCdm/_platform_specific/linux_x64/libwidevinecdm.so"),
    ("/", "usr/lib/chromium/libwidevinecdm.so"),
    ("/", "opt/google/chrome/WidevineCdm/_platform_specific/linux_x64/libwidevinecdm.so"),
    ("~", ".mozilla/firefox/*/gmp-widevinecdm/*/libwidevinecdm.so"),
    ("~", ".config/mozilla/firefox/*/gmp-widevinecdm/*/libwidevinecdm.so"),
]

# It lives in Apple's page and talks to MusicKit, the library the page itself plays with.
HOOK = r"""
(() => {
  if (window !== top || location.origin !== ORIGIN || window.__drg) return;
  const print = console.debug.bind(console);
  const say = (k, more) => print(TOKEN + JSON.stringify({ k, ...more }));
  const secs = (n) => (Number.isFinite(n) && n > 0 ? n : 0);
  const text = (...all) => String(all.find((t) => typeof t === "string" && t) ?? "");
  const about = (item) => {
    const a = item?.attributes ?? {};
    return {
      title: text(a.name, item?.title),
      artist: text(a.artistName, item?.artistName, a.curatorName),
      length: secs((a.durationInMillis ?? item?.playbackDuration ?? 0) / 1000),
    };
  };
  const entry = (kind) => (item) => ({ kind, id: String(item.id), ...about(item) });
  let mk, sent = {};
  const check = async () => {
    const wanted = [{ initDataTypes: ["cenc"], audioCapabilities: [{ contentType: 'audio/mp4; codecs="mp4a.40.2"' }] }];
    const yes = await navigator.requestMediaKeySystemAccess?.("com.widevine.alpha", wanted).catch(() => null);
    say("protected", { yes: !!yes });
  };
  // The same thing twice is no news.
  const once = (k, more) => {
    const now = JSON.stringify(more);
    if (sent[k] !== now) { sent[k] = now; say(k, more); }
  };

  const length = () => secs(mk.currentPlaybackDuration) || about(mk.nowPlayingItem).length;
  const tell = {
    signed: () => once("signed", { yes: !!mk.isAuthorized }),
    state: () => {
      const s = MusicKit.PlaybackStates;
      const now = mk.playbackState;
      once("state", {
        playing: now === s.playing,
        loading: [s.loading, s.waiting, s.stalled, s.seeking].includes(now),
        paused: now === s.paused,
        bitrate: secs(mk.bitrate),
      });
    },
    track: () => {
      const item = mk.nowPlayingItem;
      const a = item?.attributes ?? {};
      once("track", {
        track: item ? {
          ...about(item), length: length(), id: String(item.id ?? ""), album: text(a.albumName),
          art: text(a.artwork?.url).replace("{w}", "512").replace("{h}", "512"),
          preview: !!mk.previewOnly || !mk.isAuthorized,
        } : null,
      });
    },
    time: () => once("time", { at: Math.floor(secs(mk.currentPlaybackTime)) }),
    queue: () => {
      const items = mk.queue?.items ?? [];
      const at = items.indexOf(mk.nowPlayingItem);
      once("queue", { items: items.slice(0, 1000).map(entry("queue")), at: at < 0 ? mk.queue?.position ?? -1 : at });
    },
    modes: () => once("modes", { shuffle: !!mk.shuffleMode, repeat: mk.repeatMode ?? 0, volume: mk.volume }),
  };
  let soon;
  const queue = () => { clearTimeout(soon); soon = setTimeout(tell.queue, 100); };

  const ask = async (path, params) => {
    const { data } = await mk.api.music(path, params);
    if (data?.errors?.length) {
      // That is how Apple says that there is nothing in it.
      if (data.errors[0].status === "404") return { data: [] };
      throw new Error(data.errors[0].title);
    }
    return data;
  };
  const country = () => mk.storefrontId || mk.storefrontCountryCode || location.pathname.split("/")[1] || "us";
  let asked = {};
  // All of it, a page at a time, each as it comes.
  const shelf = async (list, path, kind) => {
    const turn = (asked[list] = (asked[list] ?? 0) + 1);
    for (let offset = 0, more = true; more && offset < 2000; offset += 100) {
      const page = await ask(path, { limit: 100, offset });
      if (asked[list] !== turn) return;
      more = !!page.next && page.data.length > 0;
      say("list", { list, first: offset === 0, more, items: page.data.map(entry(kind)) });
    }
  };
  const start = async (what) => {
    await mk.setQueue({ ...what, startPlaying: true });
    queue();
  };
  const orders = {
    play: () => mk.play(),
    pause: () => mk.pause(),
    toggle: () => (mk.isPlaying ? mk.pause() : mk.play()),
    stop: async () => { await mk.pause(); await mk.seekToTime(0); tell.time(); },
    next: () => mk.skipToNextItem(),
    previous: () => mk.skipToPreviousItem(),
    seek: ({ to }) => mk.seekToTime(to),
    volume: ({ to }) => { mk.volume = Math.min(1, Math.max(0, to)); },
    shuffle: ({ on }) => { mk.shuffleMode = on ? 1 : 0; tell.modes(); queue(); },
    repeat: ({ mode }) => { mk.repeatMode = mode; tell.modes(); },
    jump: ({ to }) => mk.changeToMediaAtIndex(to),
    playlists: () => shelf("playlists", "/v1/me/library/playlists", "playlist"),
    albums: () => shelf("albums", "/v1/me/library/albums", "album"),
    search: async ({ term }) => {
      const turn = (asked.search = (asked.search ?? 0) + 1);
      const { results = {} } = await ask(`/v1/catalog/${country()}/search`, { term, types: "songs,albums,playlists", limit: 25 });
      if (asked.search !== turn) return;
      const all = (name, kind, most) => (results[name]?.data ?? []).slice(0, most).map(entry(kind));
      say("list", { list: "search", first: true, more: false, items: [...all("songs", "song", 25), ...all("albums", "album", 10), ...all("playlists", "playlist", 10)] });
    },
    // Songs start with the one chosen and go on with the rest of the list.
    songs: ({ ids, at }) => start({ songs: ids, startWith: at }),
    open: ({ kind, id }) => start({ [kind]: id }),
  };
  window.__drg = async (order) => {
    try {
      if (!mk) return;
      await orders[order.do]?.(order);
    } catch (e) {
      say("failed", { order: order.do, why: text(e?.message, e?.name, String(e)).slice(0, 200) });
    }
  };

  const hook = (now) => {
    mk = now;
    sent = {};
    const on = (event, ...what) => mk.addEventListener(event, () => { if (mk === now) what.forEach((f) => f()); });
    on("playbackStateDidChange", tell.state, tell.track);
    on("nowPlayingItemDidChange", tell.track, tell.time, queue);
    on("playbackDurationDidChange", tell.track);
    on("playbackBitrateDidChange", tell.state);
    on("playbackTimeDidChange", tell.time);
    on("queueItemsDidChange", queue);
    on("queuePositionDidChange", queue);
    on("shuffleModeDidChange", tell.modes, queue);
    on("repeatModeDidChange", tell.modes);
    on("playbackVolumeDidChange", tell.modes);
    on("authorizationStatusDidChange", tell.signed);
    mk.addEventListener("mediaPlaybackError", (e) => say("failed", { order: "play", why: text(e?.message, e?.name, e?.errorCode).slice(0, 200) }));
    say("ready");
    check();
    Object.values(tell).forEach((f) => f());
  };
  // The page may take a while to load it, and may change it for another one.
  setInterval(() => {
    try {
      const now = window.MusicKit?.getInstance();
      if (now && now !== mk) hook(now);
      if (mk) tell.signed();
    } catch (_) { /* not yet */ }
  }, 1000);
})();
"""

# To sign in with a passkey, the browser has to show windows of its own, and this one has none:
# Apple's page would wait for them for ever. Without passkeys it asks for the password.
NO_PASSKEYS = r"""
(() => {
  if (!/(^|\.)apple\.com$/.test(location.hostname) && !LOCAL) return;
  delete window.PublicKeyCredential;
  const all = window.CredentialsContainer?.prototype;
  for (const name of ["get", "create"]) {
    const before = all?.[name];
    if (before) all[name] = function (what) {
      return what?.publicKey ? Promise.reject(new DOMException("No passkeys here", "NotAllowedError")) : before.call(this, what);
    };
  }
})();
"""


def widevine() -> Path | None:
    """The newest of the first place that has one."""
    for base, pattern in WIDEVINE:
        found = list(Path(base).expanduser().glob(pattern))
        if found:
            return max(found, key=lambda f: f.stat().st_mtime)
    return None


def prepare() -> None:
    """What the web engine only reads before it starts."""
    flags = [
        os.environ.get("QTWEBENGINE_CHROMIUM_FLAGS", ""),
        # The media keys and the sound panel are drg-music's business: two players would show.
        "--disable-features=HardwareMediaKeyHandling,MediaSessionService",
        # It is never in view, and still has to go on to the next song.
        "--disable-renderer-backgrounding --disable-background-timer-throttling",
    ]
    module = widevine()
    if module and " " not in str(module):
        flags.append(f"--widevine-path={module}")
    os.environ["QTWEBENGINE_CHROMIUM_FLAGS"] = " ".join(flags).strip()


prepare()
try:
    from PyQt6 import sip
    from PyQt6.QtCore import QSocketNotifier, QTimer, QUrl
    from PyQt6.QtGui import QDesktopServices, QIcon, QKeySequence, QShortcut
    from PyQt6.QtWebEngineCore import QWebEnginePage, QWebEngineProfile, QWebEngineScript, QWebEngineSettings
    from PyQt6.QtWebEngineWidgets import QWebEngineView
    from PyQt6.QtWidgets import QApplication
except ImportError as e:
    print(json.dumps({"k": "missing", "what": str(e)}), flush=True)
    sys.exit(3)


def say(k: str, **more) -> None:
    try:
        print(json.dumps({"k": k, **more}), flush=True)
    except BrokenPipeError:
        os._exit(0)


def is_apple(url: QUrl) -> bool:
    return url.scheme() == "https" and (url.host() == "apple.com" or url.host().endswith(".apple.com"))


def add_script(scripts, name: str, code: str, frames: bool) -> None:
    """Before anything of the page, and among its own things."""
    script = QWebEngineScript()
    script.setName(name)
    script.setInjectionPoint(QWebEngineScript.InjectionPoint.DocumentCreation)
    script.setWorldId(QWebEngineScript.ScriptWorldId.MainWorld)
    script.setRunsOnSubFrames(frames)
    script.setSourceCode(code)
    scripts.insert(script)


class Page(QWebEnginePage):
    def __init__(self, profile: QWebEngineProfile, home: QUrl, view: "View") -> None:
        super().__init__(profile, view)
        self.home, self.view = home, view
        # Nothing else the page writes can pass for news.
        self.token = secrets.token_hex(16)
        self.newWindowRequested.connect(self.another)

    def is_ours(self, url: QUrl) -> bool:
        return is_apple(url) or (url.scheme(), url.host(), url.port()) == (self.home.scheme(), self.home.host(), self.home.port())

    def javaScriptConsoleMessage(self, _level, message: str, _line: int, _source: str) -> None:
        if message.startswith(self.token):
            self.view.news(message[len(self.token):])

    def acceptNavigationRequest(self, url: QUrl, _kind, main: bool) -> bool:
        if not main or self.is_ours(url) or url.toString() == "about:blank":
            return True
        # Nothing here shows the address, so another page could pass for Apple's.
        if url.scheme() in ("http", "https"):
            QDesktopServices.openUrl(url)
        return False

    def another(self, request) -> None:
        """Signing in may need a window of its own."""
        if self.is_ours(request.requestedUrl()):
            self.view.popup(request)
        elif request.requestedUrl().scheme() in ("http", "https"):
            QDesktopServices.openUrl(request.requestedUrl())


class View(QWebEngineView):
    def __init__(self, home: QUrl) -> None:
        super().__init__()
        self.home, self.signing, self.popups = home, False, []
        self.setWindowTitle("Apple Music")
        self.resize(1100, 760)
        self.profile = QWebEngineProfile("music", self)
        # Apple turns down the browsers it does not know, and this one is Chromium.
        self.profile.setHttpUserAgent(re.sub(r" QtWebEngine/\S+", "", self.profile.httpUserAgent()))
        self.profile.setPersistentCookiesPolicy(QWebEngineProfile.PersistentCookiesPolicy.ForcePersistentCookies)
        page = Page(self.profile, home, self)
        origin = home.toString(QUrl.UrlFormattingOption.RemovePath | QUrl.UrlFormattingOption.RemoveQuery)
        hook = HOOK.replace("ORIGIN", json.dumps(origin), 1).replace("TOKEN", json.dumps(page.token), 1)
        add_script(page.scripts(), "drg", hook, False)
        # In every frame, and in the windows it may open to sign in.
        add_script(self.profile.scripts(), "drg-passkeys", NO_PASSKEYS.replace("LOCAL", json.dumps(not is_apple(home))), True)
        page.settings().setAttribute(QWebEngineSettings.WebAttribute.PlaybackRequiresUserGesture, False)
        page.settings().setAttribute(QWebEngineSettings.WebAttribute.ErrorPageEnabled, False)
        page.loadFinished.connect(self.loaded)
        page.renderProcessTerminated.connect(lambda *_: (say("lost"), QTimer.singleShot(1000, self.reload)))
        self.setPage(page)
        QShortcut(QKeySequence("Ctrl+W"), self, activated=self.close)
        QShortcut(QKeySequence("Ctrl+R"), self, activated=self.reload)
        page.load(home)

    def loaded(self, good: bool) -> None:
        if not good:
            say("offline")
            QTimer.singleShot(5000, lambda: self.page().load(self.home))

    def news(self, line: str) -> None:
        try:
            what = json.loads(line)
        except ValueError:
            return
        if what.get("k") == "signed" and what.get("yes") and self.signing:
            # Signed in: this window has nothing else to do.
            self.signing = False
            QTimer.singleShot(1500, self.close)
        say(**what)

    def popup(self, request) -> None:
        view = QWebEngineView()
        page = Page(self.profile, self.home, self)
        view.setPage(page)
        view.setWindowTitle("Apple Music")
        view.resize(700, 800)
        page.windowCloseRequested.connect(view.close)
        self.popups = [p for p in self.popups if p.isVisible()] + [view]
        request.openIn(page)
        view.show()

    def order(self, what: dict) -> None:
        match what.get("do"):
            case "quit":
                QApplication.quit()
            case "show" | "sign in" as how:
                self.signing = how == "sign in"
                self.show()
                self.raise_()
                self.activateWindow()
            case str():
                self.page().runJavaScript(f"window.__drg && void window.__drg({json.dumps(what)})")

    def closeEvent(self, event) -> None:
        # The music goes on.
        event.ignore()
        self.hide()


class Orders:
    """A line each. When nobody is left to give them, it ends."""

    def __init__(self, view: View) -> None:
        self.view, self.half = view, b""
        self.notifier = QSocketNotifier(sys.stdin.fileno(), QSocketNotifier.Type.Read)
        self.notifier.activated.connect(self.read)

    def read(self, *_) -> None:
        new = os.read(sys.stdin.fileno(), 65536)
        if not new:
            self.notifier.setEnabled(False)
            QApplication.quit()
            return
        *lines, self.half = (self.half + new).split(b"\n")
        for line in lines:
            try:
                what = json.loads(line)
            except ValueError:
                continue
            if isinstance(what, dict):
                self.view.order(what)


def main() -> int:
    QApplication.setApplicationName("drg-music")
    # Hyprland and the icon go by this name.
    QApplication.setDesktopFileName("drg-music-web")
    app = QApplication(sys.argv[:1])
    app.setQuitOnLastWindowClosed(False)
    app.setWindowIcon(QIcon.fromTheme("apple-music"))
    view = View(QUrl(os.environ.get("DRG_MUSIC_PAGE", HOME)))
    orders = Orders(view)  # noqa: F841
    app.exec()
    sys.stdout.flush()
    # The page before its profile, which then writes the session down.
    sip.delete(view.page())
    sip.delete(view.profile)
    return 0


if __name__ == "__main__":
    sys.exit(main())
