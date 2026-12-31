#!/usr/bin/env python3
"""The questions of WhatsApp and Telegram (system/webapp.py), with a page and a camera made up.

    xvfb-run ./tests/webapp.py

It needs PyQt6 with WebEngine, and takes about half a minute. It keeps nothing.
"""

import http.server
import importlib.util
import os
import sys
import tempfile
import threading
from pathlib import Path

home = tempfile.TemporaryDirectory()
os.environ.update(
    HOME=home.name,
    XDG_STATE_HOME=f"{home.name}/state",
    XDG_CONFIG_HOME=f"{home.name}/config",
    XDG_DATA_HOME=f"{home.name}/data",
    XDG_CACHE_HOME=f"{home.name}/cache",
    QT_QPA_PLATFORM="xcb",
    QTWEBENGINE_CHROMIUM_FLAGS="--use-fake-device-for-media-stream" + (" --no-sandbox" if os.getuid() == 0 else ""),
)

from PyQt6.QtCore import QTimer, QUrl  # noqa: E402
from PyQt6.QtWidgets import QApplication  # noqa: E402

spec = importlib.util.spec_from_file_location("webapp", Path(__file__).parent.parent / "system/webapp.py")
webapp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(webapp)


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<title>x</title>")

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
threading.Thread(target=server.serve_forever, daemon=True).start()

MIC, CAMERA, BOTH, SCREEN = ("microphone",), ("camera",), ("camera", "microphone"), ("screen",)
CALL = {MIC: "getUserMedia({audio:true})", CAMERA: "getUserMedia({video:true})", BOTH: "getUserMedia({audio:true,video:true})", SCREEN: "getDisplayMedia({video:true})"}
# What the page asks for, the button (None: it does not ask) and whether it gets it.
STEPS = [
    (MIC, "Do not allow", False),
    (MIC, "Until I close it", True),
    (MIC, None, True),
    (BOTH, "Do not allow", False),
    (CAMERA, "Always allow", True),
    (CAMERA, None, True),
    (SCREEN, "Only this time", True),
    (SCREEN, "Do not allow", False),
]
failures = 0


def check(what: str, good: bool) -> None:
    global failures
    failures += not good
    print("ok   " if good else "FAILS", what)


app = QApplication(sys.argv[:1])
window = webapp.Window("whatsapp", "WhatsApp", QUrl(f"http://localhost:{server.server_port}/"), "whatsapp")
window.show()
page = window.page()


def step(n: int) -> None:
    if n == len(STEPS):
        check("only what was allowed for good is kept", page.answers.known() == {"camera"})
        app.quit()
        return
    what, button, gets = STEPS[n]
    # The answer comes with the stream still there after a while: nothing cut it.
    page.runJavaScript(
        f"window.r='';navigator.mediaDevices.{CALL[what]}.then(s=>setTimeout(()=>{{r=s.getTracks().every(t=>t.readyState=='live')?'live':'cut';s.getTracks().forEach(t=>t.stop())}},1700),()=>r='no')"
    )

    def answer() -> None:
        box = page.questions[what][0] if what in page.questions else None
        check(f"{n + 1}. {'+'.join(what)}: {'asks' if button else 'does not ask'}", (box is not None) == (button is not None))
        if box and button:
            next(b for b in box.buttons() if b.text().replace("&", "") == button).click()
        QTimer.singleShot(2500, lambda: page.runJavaScript("window.r", ended))

    def ended(result: str) -> None:
        check(f"{n + 1}. {'+'.join(what)}: {button or 'by itself'}, {result}", result == ("live" if gets else "no"))
        step(n + 1)

    QTimer.singleShot(800, answer)


started = []
page.loadFinished.connect(lambda _: started or (started.append(1), QTimer.singleShot(300, lambda: step(0))))
QTimer.singleShot(55000, lambda: (check("in time", False), app.quit()))
app.exec()
sys.stdout.flush()
os._exit(bool(failures))
