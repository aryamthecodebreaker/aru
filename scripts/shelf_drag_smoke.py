"""Drags a file out of the Shelf on a real Windows or Mac desktop (the CI
runner), with real mouse events: into a folder window, into a web page's file
box, and back onto the notch. Run by .github/workflows/shelf-drag-smoke.yml.

    python scripts/shelf_drag_smoke.py <path to aru> <screenshot dir>

Everything it touches is made here, in a temporary folder.
"""

import http.server
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import unicodedata
from pathlib import Path
from urllib.parse import unquote

ARU, SHOTS = sys.argv[1], Path(sys.argv[2])
SHOTS.mkdir(parents=True, exist_ok=True)
WIN = sys.platform == "win32"
DATA = Path(os.environ["APPDATA"]) / "dev.aru.app" if WIN else Path.home() / "Library/Application Support/dev.aru.app"

LAB = Path(tempfile.mkdtemp(prefix="aru-shelf-")).resolve()
SRC, DST = LAB / "from", LAB / "shelf-drop-here"
SRC.mkdir()
DST.mkdir()
FILE = SRC / "my résumé #1 100%.txt"
FILE.write_text("hello")
GONE = SRC / "gone.txt"

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)


def wait(f, secs):
    end = time.time() + secs
    while time.time() < end:
        v = f()
        if v:
            return v
        time.sleep(0.2)
    return None


# ----------------------------------------------------- mouse, windows, pictures

if WIN:
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.SetProcessDPIAware()
    W, H = user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)

    class MOUSEINPUT(ctypes.Structure):
        _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t)]

    class INPUT(ctypes.Structure):
        _fields_ = [("type", wintypes.DWORD), ("mi", MOUSEINPUT)]

    def _mouse(x, y, flags):
        i = INPUT(type=0, mi=MOUSEINPUT(int(x), int(y), 0, flags, 0, 0))
        user32.SendInput(1, ctypes.byref(i), ctypes.sizeof(INPUT))

    def _move(x, y, held):
        _mouse(x * 65535 / (W - 1), y * 65535 / (H - 1), 0x8001)

    def _button(x, y, down):
        _mouse(0, 0, 0x2 if down else 0x4)

    def window(title):
        """The visible window whose title starts so."""
        found = []

        def cb(h, _):
            b = ctypes.create_unicode_buffer(256)
            user32.GetWindowTextW(h, b, 256)
            if b.value.startswith(title) and user32.IsWindowVisible(h):
                found.append(h)
            return True

        user32.EnumWindows(ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)(cb), 0)
        return found[0] if found else None

    def notch():
        """Centre of the notch and its size against the usual."""
        h = wait(lambda: window("Aru notch"), 60)
        r = wintypes.RECT()
        user32.GetWindowRect(h, ctypes.byref(r))
        return (r.left + r.right) // 2, (r.right - r.left) / 1480

    def show(title, x, y, w, h):
        found = wait(lambda: window(title), 30)
        if found:
            user32.ShowWindow(found, 9)
            user32.MoveWindow(found, x, y, w, h, True)
            user32.SetForegroundWindow(found)
        return found

    def open_folder(x, y, w, h):
        subprocess.Popen(["explorer", str(DST)])
        return show(DST.name, x, y, w, h)

    def open_page(url, x, y, w, h):
        edge = next(p for p in (Path(os.environ[k]) / "Microsoft/Edge/Application/msedge.exe" for k in ("ProgramFiles(x86)", "ProgramFiles")) if p.exists())
        subprocess.Popen([edge, f"--app={url}", f"--user-data-dir={LAB / 'edge'}", "--no-first-run", "--disable-sync"])
        return show("Drop a file", x, y, w, h)

    def shot(name):
        from PIL import ImageGrab

        ImageGrab.grab().save(SHOTS / f"{name}.png")

else:
    import ctypes
    import ctypes.util

    cg = ctypes.cdll.LoadLibrary(ctypes.util.find_library("CoreGraphics"))

    class P(ctypes.Structure):
        _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]

    cg.CGMainDisplayID.restype = ctypes.c_uint32
    cg.CGDisplayPixelsWide.restype = cg.CGDisplayPixelsHigh.restype = ctypes.c_size_t
    cg.CGEventSourceCreate.restype = ctypes.c_void_p
    cg.CGEventSourceCreate.argtypes = [ctypes.c_int32]
    cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
    cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, P, ctypes.c_uint32]
    cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
    W, H = cg.CGDisplayPixelsWide(cg.CGMainDisplayID()), cg.CGDisplayPixelsHigh(cg.CGMainDisplayID())
    HAND = cg.CGEventSourceCreate(1)

    def _mouse(kind, x, y):
        cg.CGEventPost(0, cg.CGEventCreateMouseEvent(HAND, kind, P(x, y), 0))

    def _move(x, y, held):
        _mouse(6 if held else 5, x, y)

    def _button(x, y, down):
        _mouse(1 if down else 2, x, y)

    def notch():
        time.sleep(8)
        return W // 2, 1.0

    def script(text):
        r = subprocess.run(["osascript", "-e", text], capture_output=True, text=True, timeout=60)
        if r.returncode:
            print("osascript:", r.stderr.strip())
        return r.returncode == 0

    def open_folder(x, y, w, h):
        subprocess.run(["open", str(DST)])
        time.sleep(3)
        return script(f'tell application "Finder" to set bounds of front window to {{{x}, {y}, {x + w}, {y + h}}}')

    def open_page(url, x, y, w, h):
        chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
        args = [f"--app={url}", f"--user-data-dir={LAB / 'chrome'}", "--no-first-run", "--no-default-browser-check", "--use-mock-keychain", f"--window-position={x},{y}", f"--window-size={w},{h}"]
        subprocess.Popen([chrome, *args], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return True

    def shot(name):
        subprocess.run(["screencapture", "-x", str(SHOTS / f"{name}.png")])


at = [W // 2, H - 40]


def glide(x, y, held=False, steps=20):
    """In steps, as a hand would: the notch ignores a pointer flying past."""
    x0, y0 = at
    for s in range(1, steps + 1):
        _move(x0 + (x - x0) * s / steps, y0 + (y - y0) * s / steps, held)
        time.sleep(0.02)
    at[:] = [x, y]


def button(down):
    _button(*at, down)
    time.sleep(0.1)


# ------------------------------------------------------------------ the page

got = []
PAGE = """<!doctype html><meta charset=utf-8><title>Drop a file</title><body style="margin:0;background:#dfd">
<input type=file id=f style="position:fixed;inset:0;width:100%;height:100%;font-size:30px">
<script>f.onchange = async () => { const x = f.files[0]; await fetch("/got", { method: "POST", body: encodeURIComponent(x.name + ":" + await x.text()) }); };</script>"""


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(PAGE.encode())

    def do_POST(self):
        said = unquote(self.rfile.read(int(self.headers["Content-Length"])).decode())
        got.append(unicodedata.normalize("NFC", said))  # a Mac spells é in two parts
        self.send_response(204)
        self.end_headers()

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()


# ------------------------------------------------------------------------ Aru


def settings(**new):
    db = sqlite3.connect(DATA / "aru.db", timeout=10)
    try:
        for k, v in new.items():
            db.execute("INSERT INTO settings(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value", (k.replace("__", "."), v))
        db.commit()
        row = db.execute("SELECT value FROM settings WHERE key = 'shelf.items'").fetchone()
        return json.loads(row[0]) if row else []
    finally:
        db.close()


def start():
    p = subprocess.Popen([ARU, "--background"])
    time.sleep(12)
    return p


def stop(p):
    p.kill()
    p.wait()
    if WIN:
        subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
    else:
        subprocess.run(["pkill", "-x", "aru"])
    time.sleep(2)


stop(start())
settings(notch__panel="shelf", notch__x="0.5", tour__done="1", shelf__items=json.dumps([{"kind": "file", "value": str(p), "at": 1} for p in (FILE, GONE)]))
aru = start()
cx, z = notch()
# Notch.tsx: the first two rows. In the middle of the screen the board has no strip above its header.
ROW, GONE_ROW = (cx - 200 * z, 118 * z), (cx - 200 * z, 160 * z)
LOW = int(500 * z)
print(f"screen {W}x{H}, notch at {cx}, size {z:.2f}, lab {LAB}", flush=True)


def dropped():
    return [f for f in os.listdir(DST) if f != ".DS_Store"]  # Finder's own


def drag(row, to, name, hold=0.6):
    """Open the notch, press on a row, carry it to a spot and let go."""
    glide(W // 2, H - 40)
    time.sleep(2.2)
    glide(cx, 12)
    time.sleep(1.8)
    glide(*row)
    shot(f"{name}-open")
    time.sleep(0.3)
    button(True)
    glide(row[0] + 40, row[1] + 12, True)
    time.sleep(0.4)
    glide(*to, held=True)
    glide(to[0] + 4, to[1] + 4, True, 4)
    time.sleep(hold)
    shot(f"{name}-held")
    button(False)
    time.sleep(1.5)
    shot(f"{name}-after")


try:
    ok = open_folder(20, LOW, W - 40, H - LOW - 50)
    check("a folder window is open", ok)
    time.sleep(2)
    spot = (W * 0.6, LOW + (H - LOW - 50) * 0.7)
    drag(ROW, spot, "folder", hold=3)
    copied = DST / FILE.name
    check("the file is copied into the folder", wait(lambda: copied.exists() and copied.read_text() == "hello", 8), os.listdir(DST))
    check("the file itself stays where it was", FILE.read_text() == "hello")

    open_page(f"http://127.0.0.1:{server.server_port}/", 20, LOW, W - 40, H - LOW - 50)
    time.sleep(8)
    drag(ROW, spot, "page")
    check("a web page gets the file", wait(lambda: got, 8) and got[0] == f"{FILE.name}:hello", got)

    before = settings()
    drag(ROW, (cx, 330 * z), "back")
    check("dropped back on the notch, it isn't added twice", len(settings()) == len(before) == 2, len(settings()))

    drag(GONE_ROW, spot, "gone")
    check("a file that's gone drops nothing", len(got) == 1 and dropped() == [FILE.name], (got, dropped()))
    check("Aru is still running", aru.poll() is None)
finally:
    button(False)
    log = DATA / "aru.log"
    if log.exists():
        print("---- aru.log (tail)")
        print(log.read_text(encoding="utf-8", errors="replace")[-2500:])
    stop(aru)
sys.exit(0 if results and all(results) else 1)
