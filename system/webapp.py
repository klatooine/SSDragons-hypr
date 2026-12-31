#!/usr/bin/env python3
"""A page as an application: its window, and nothing of a browser around it.

    drg-web whatsapp

It keeps its own session, apart from Firefox. What it links to opens in the browser, its
notifications are those of the desktop, and a second start goes to the window already open.
"""

import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

from PyQt6.QtCore import QProcess, QStandardPaths, QTimer, QUrl
from PyQt6.QtGui import QColor, QDesktopServices, QIcon, QKeySequence, QShortcut
from PyQt6.QtNetwork import QLocalServer, QLocalSocket
from PyQt6.QtWebEngineCore import (
    QWebEnginePage,
    QWebEnginePermission,
    QWebEngineProfile,
    QWebEngineSettings,
)
from PyQt6.QtWebEngineWidgets import QWebEngineView
from PyQt6.QtWidgets import QApplication, QMenu, QMessageBox

# name: title, address, icon
APPS = {
    "whatsapp": ("WhatsApp", "https://web.whatsapp.com", "whatsapp"),
    "telegram": ("Telegram", "https://web.telegram.org", "telegram"),
}

Kind = QWebEnginePermission.PermissionType
ALLOWED = {Kind.Notifications, Kind.ClipboardReadWrite}
# These ask first. Qt never remembers the answer to them: Answers does.
ASKED = {
    Kind.MediaAudioCapture: ("microphone",),
    Kind.MediaVideoCapture: ("camera",),
    Kind.MediaAudioVideoCapture: ("camera", "microphone"),
    Kind.DesktopVideoCapture: ("screen",),
    Kind.DesktopAudioVideoCapture: ("screen",),
}
SPANISH = {
    "{} wants to use the microphone": "{} quiere usar el micrófono",
    "{} wants to use the camera": "{} quiere usar la cámara",
    "{} wants to use the camera and the microphone": "{} quiere usar la cámara y el micrófono",
    "{} wants to see your screen": "{} quiere ver tu pantalla",
    "Always allow": "Permitir siempre",
    "Until I close it": "Hasta que la cierre",
    "Only this time": "Solo esta vez",
    "Do not allow": "No permitir",
}


def language() -> str:
    base = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    try:
        return tomllib.loads((base / "drg/settings.toml").read_text()).get("language", "en")
    except (OSError, ValueError):
        return "en"


def t(text: str) -> str:
    return SPANISH.get(text, text) if language() == "es" else text


class Answers:
    """What may be used without asking again. Settings, Privacy, deletes the file."""

    def __init__(self, name: str) -> None:
        base = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state")
        self.file = base / "drg" / f"web-{name}.json"

    def known(self) -> set[str]:
        try:
            all_ = json.loads(self.file.read_text())
        except (OSError, ValueError):
            return set()
        return {what for what in all_ if isinstance(what, str)} if isinstance(all_, list) else set()

    def add(self, what: tuple[str, ...]) -> None:
        try:
            self.file.parent.mkdir(parents=True, exist_ok=True)
            self.file.write_text(json.dumps(sorted(self.known() | set(what))))
        except OSError as e:
            print(f"{self.file}: {e}", file=sys.stderr)


def open_outside(url: QUrl) -> None:
    if url.scheme() in ("http", "https", "mailto", "tel"):
        QDesktopServices.openUrl(url)


class Page(QWebEnginePage):
    def __init__(self, profile: QWebEngineProfile, home: QUrl, parent) -> None:
        super().__init__(profile, parent)
        self.home = home
        self.answers = Answers(parent.name)
        self.questions: dict[tuple[str, ...], tuple[QMessageBox, list[QWebEnginePermission]]] = {}
        self.newWindowRequested.connect(lambda request: open_outside(request.requestedUrl()))
        self.permissionRequested.connect(self.permission)
        self.fullScreenRequested.connect(self.full_screen)

    def is_ours(self, url: QUrl) -> bool:
        return url.scheme() == self.home.scheme() and url.host() == self.home.host() and url.port() == self.home.port()

    def acceptNavigationRequest(self, url: QUrl, kind, main: bool) -> bool:
        # What the page itself makes, such as a file to download, says so after "blob:".
        inner = QUrl(url.path()) if url.scheme() == "blob" else url
        if not main or self.is_ours(url):
            return True
        if kind == QWebEnginePage.NavigationType.NavigationTypeLinkClicked:
            open_outside(url)
            return False
        # Nothing here shows the address, so another page could pass for this one.
        return self.is_ours(inner)

    def permission(self, asked: QWebEnginePermission) -> None:
        kind, what = asked.permissionType(), ASKED.get(asked.permissionType())
        if not self.is_ours(asked.origin()) or (what is None and kind not in ALLOWED):
            asked.deny()
        elif what is None:
            asked.grant()
        elif self.answers.known().issuperset(what):
            self.answer(QWebEnginePermission(asked), True)
        elif what in self.questions:
            # The page insists while the question is open: one answer is enough.
            self.questions[what][1].append(QWebEnginePermission(asked))
        else:
            self.ask(what, QWebEnginePermission(asked))

    def answer(self, asked: QWebEnginePermission, yes: bool) -> None:
        asked.grant() if yes else asked.deny()
        # Qt keeps the answer until the window closes. It has to forget a no, or there would be no
        # second chance, and any answer about the screen. Forgetting a yes about the camera or the
        # microphone would cut the call.
        if not yes or ASKED[asked.permissionType()] == ("screen",):
            QTimer.singleShot(1000, asked.reset)

    def ask(self, what: tuple[str, ...], asked: QWebEnginePermission) -> None:
        texts = {
            ("microphone",): "{} wants to use the microphone",
            ("camera",): "{} wants to use the camera",
            ("camera", "microphone"): "{} wants to use the camera and the microphone",
            ("screen",): "{} wants to see your screen",
        }
        box = QMessageBox(self.parent())
        box.setWindowTitle(self.parent().title)
        box.setText(t(texts[what]).format(self.parent().title))
        no = box.addButton(t("Do not allow"), QMessageBox.ButtonRole.RejectRole)
        # The screen is a question for each time.
        screen = what == ("screen",)
        once = box.addButton(t("Only this time" if screen else "Until I close it"), QMessageBox.ButtonRole.AcceptRole)
        always = None if screen else box.addButton(t("Always allow"), QMessageBox.ButtonRole.AcceptRole)
        box.setDefaultButton(once)
        box.setEscapeButton(no)
        self.questions[what] = (box, [asked])

        def answered(*_) -> None:
            _, waiting = self.questions.pop(what)
            chosen = box.clickedButton()
            if always is not None and chosen is always:
                self.answers.add(what)
            for one in waiting:
                self.answer(one, chosen is not None and chosen in (once, always))
            box.deleteLater()

        box.finished.connect(answered)
        # Without stopping the page: a call may be coming in.
        box.open()

    def full_screen(self, request) -> None:
        request.accept()
        window = self.parent()
        window.showFullScreen() if request.toggleOn() else window.showNormal()


class Window(QWebEngineView):
    def __init__(self, name: str, title: str, home: QUrl, icon: str) -> None:
        super().__init__()
        self.name, self.title, self.icon = name, title, icon
        self.setWindowTitle(title)
        self.resize(1200, 800)
        profile = QWebEngineProfile(name, self)
        # WhatsApp turns down the browsers it does not know, and this one is Chromium.
        profile.setHttpUserAgent(re.sub(r" QtWebEngine/\S+", "", profile.httpUserAgent()))
        profile.setPersistentCookiesPolicy(QWebEngineProfile.PersistentCookiesPolicy.ForcePersistentCookies)
        profile.setNotificationPresenter(self.notify)
        profile.downloadRequested.connect(self.download)
        page = Page(profile, home, self)
        page.setBackgroundColor(QColor("#111b21"))
        options, settings = QWebEngineSettings.WebAttribute, page.settings()
        for option in (options.FullScreenSupportEnabled, options.JavascriptCanAccessClipboard, options.ScreenCaptureEnabled):
            settings.setAttribute(option, True)
        for option in (options.PlaybackRequiresUserGesture, options.ErrorPageEnabled):
            settings.setAttribute(option, False)
        page.titleChanged.connect(lambda text: self.setWindowTitle(text or title))
        # Without a connection, or if it breaks, it tries again on its own.
        page.loadFinished.connect(lambda good: good or QTimer.singleShot(5000, lambda: page.load(home)))
        page.renderProcessTerminated.connect(lambda *_: QTimer.singleShot(1000, self.reload))
        self.setPage(page)
        for keys, action in {
            "Ctrl+R": self.reload,
            "F5": self.reload,
            "Ctrl++": lambda: self.setZoomFactor(self.zoomFactor() + 0.1),
            "Ctrl+=": lambda: self.setZoomFactor(self.zoomFactor() + 0.1),
            "Ctrl+-": lambda: self.setZoomFactor(self.zoomFactor() - 0.1),
            "Ctrl+0": lambda: self.setZoomFactor(1.0),
            "Ctrl+Q": self.close,
            "Ctrl+W": self.close,
        }.items():
            QShortcut(QKeySequence(keys), self, activated=action)
        page.load(home)

    def contextMenuEvent(self, event) -> None:
        # Only what has to do with text: going back or reloading are things of a browser.
        actions, flags = QWebEnginePage.WebAction, self.lastContextMenuRequest()
        menu = QMenu(self)
        if flags.isContentEditable():
            wanted = (actions.Undo, actions.Cut, actions.Copy, actions.Paste, actions.SelectAll)
        elif flags.selectedText():
            wanted = (actions.Copy,)
        else:
            wanted = ()
        for action in wanted:
            menu.addAction(self.page().action(action))
        if wanted:
            menu.popup(event.globalPos())

    def notify(self, note) -> None:
        """Through notify-send, which waits and says if it was clicked."""
        process = QProcess(self)

        def ended(*_) -> None:
            if process.readAllStandardOutput().data().strip() == b"default":
                note.click()
                self.come_forward()
            process.deleteLater()

        process.finished.connect(ended)
        process.start("notify-send", ["--app-name", self.title, "--icon", self.icon, "--action", "default=", "--", note.title(), note.message()])
        note.show()

    def download(self, item) -> None:
        folder = QStandardPaths.writableLocation(QStandardPaths.StandardLocation.DownloadLocation)
        item.setDownloadDirectory(folder)

        def changed() -> None:
            if item.isFinished():
                done = item.state() == item.DownloadState.DownloadCompleted
                text = f"{'✓' if done else '✗'} {item.downloadFileName()}"
                subprocess.Popen(["notify-send", "--app-name", self.title, "--icon", self.icon, "--", text, folder])

        item.isFinishedChanged.connect(changed)
        item.accept()

    def come_forward(self) -> None:
        self.show()
        self.raise_()
        self.activateWindow()
        # On Wayland only Hyprland can.
        try:
            subprocess.Popen(["hyprctl", "dispatch", f'hl.dsp.focus({{ window = "class:drg-web-{self.name}" }})'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except OSError:
            pass


def main() -> int:
    name = sys.argv[1] if len(sys.argv) == 2 else ""
    if name not in APPS:
        print(f"drg-web {'|'.join(APPS)}", file=sys.stderr)
        return 2
    title, address, icon = APPS[name]
    QApplication.setApplicationName("drg-web")
    # Hyprland and the icon go by this name.
    QApplication.setDesktopFileName(f"drg-web-{name}")
    app = QApplication(sys.argv[:1])
    app.setWindowIcon(QIcon.fromTheme(icon))

    channel = f"drg-web-{name}"
    other = QLocalSocket()
    other.connectToServer(channel)
    if other.waitForConnected(300):
        return 0
    QLocalServer.removeServer(channel)
    server = QLocalServer()
    server.setSocketOptions(QLocalServer.SocketOption.UserAccessOption)
    server.listen(channel)

    window = Window(name, title, QUrl(address), icon)
    server.newConnection.connect(lambda: (server.nextPendingConnection().close(), window.come_forward()))
    window.show()
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
