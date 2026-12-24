"""Does the pill tuck away behind a full-screen app, and stay in sight with
"Stay on top of full screen" on? Looks at the real screen, on a real Windows
desktop (the CI runner). Run by .github/workflows/notch-drag-smoke.yml.

    python scripts/over_fullscreen_smoke.py <path to aru.exe> [screenshot folder]
"""

import ctypes
import os
import sqlite3
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes

from PIL import ImageGrab

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SetProcessDPIAware()

ARU = sys.argv[1]
OUT = sys.argv[2] if len(sys.argv) > 2 else "over-fullscreen"
os.makedirs(OUT, exist_ok=True)
DATA = os.path.join(os.environ["APPDATA"], "dev.aru.app")
HERE = os.path.dirname(os.path.abspath(__file__))
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
MAGENTA = (255, 0, 255)
results = []


def check(name, ok, detail=""):
    results.append(ok)
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)


def notch_rect():
    h = user32.FindWindowW(None, "Aru notch")
    if not h or not user32.IsWindowVisible(h):
        return None
    r = wintypes.RECT()
    user32.GetWindowRect(h, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def start_aru():
    aru = subprocess.Popen([ARU, "--background"])
    for _ in range(90):
        if notch_rect():
            time.sleep(8)
            return aru
        time.sleep(1)
    print("::error::the notch window never showed")
    sys.exit(1)


def stop_aru():
    subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
    time.sleep(3)


def look(name):
    """(is the full-screen window really up, is the pill in sight)"""
    shot = ImageGrab.grab().convert("RGB")
    shot.save(os.path.join(OUT, f"{name}.png"))
    l, t, r, _ = notch_rect()
    cx = (l + r) // 2
    middle = shot.getpixel((shot.width // 2, shot.height * 3 // 4))
    # The strip where the pill hangs: all magenta when it's tucked away,
    # mostly the pill's black when it isn't.
    strip = [shot.getpixel((x, t + 6)) for x in range(cx - 80, cx + 80, 4)]
    dark = sum(max(p) < 60 for p in strip)
    return near(middle), dark > len(strip) // 2, f"{dark}/{len(strip)} dark, middle {middle}"


def near(p):
    return all(abs(a - b) < 12 for a, b in zip(p, MAGENTA))


def hover(name):
    """Resting on the pill wiggles it; the board stays shut until a click."""
    l, t, r, _ = notch_rect()
    cx = (l + r) // 2

    def board():
        shot = ImageGrab.grab().convert("RGB")
        return max(shot.getpixel((x, t + 250))[0] < 90 for x in (cx - 100, cx, cx + 100)), shot

    user32.SetCursorPos(cx, t + 12)
    user32.mouse_event(1, 1, 0, 0, 0)
    time.sleep(2.5)
    is_open, shot = board()
    shot.save(os.path.join(OUT, f"{name}-hover.png"))
    check(f"{name}: hovering doesn't open the board", not is_open)
    user32.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    user32.mouse_event(4, 0, 0, 0, 0)
    time.sleep(2)
    is_open, shot = board()
    shot.save(os.path.join(OUT, f"{name}-click.png"))
    check(f"{name}: a click opens it", is_open)
    user32.SetCursorPos(200, user32.GetSystemMetrics(1) - 200)
    time.sleep(2.5)
    is_open, shot = board()
    check(f"{name}: moving away folds it", not is_open)
    _, seen, detail = look(f"{name}-folded")
    check(f"{name}: and the pill is still there", seen, detail)


def over(name, start, want):
    app = start()
    # Edge's first start can take longer than 8 s to paint: wait for the
    # window itself, then give Aru's once-a-second check time to act.
    for _ in range(40):
        time.sleep(1)
        if look(f"{name}-waiting")[0]:
            break
    time.sleep(7)
    up, seen, detail = look(name)
    check(f"{name}: pill {'stays' if want else 'tucks away'}", up and seen == want, detail)
    if name == "on-window":
        hover(name)
    subprocess.run(["taskkill", "/F", "/T", "/PID", str(app.pid)], capture_output=True)
    time.sleep(4)
    _, seen, detail = look(f"{name}-after")
    check(f"{name}: pill there once it closes", seen, detail)


def window(*args):
    return lambda: subprocess.Popen([sys.executable, os.path.join(HERE, "fullscreen_window.py"), *args])


def browser():
    page = os.path.join(tempfile.gettempdir(), "aru-full.html")
    with open(page, "w") as f:
        f.write("<title>Film</title><body style='background:#f0f;margin:0'>")
    profile = tempfile.mkdtemp()
    return subprocess.Popen([EDGE, f"--user-data-dir={profile}", "--no-first-run", "--kiosk", f"file:///{page}", "--edge-kiosk-type=fullscreen"])


user32.SetCursorPos(200, user32.GetSystemMetrics(1) - 200)
start_aru()
over("off-window", window(), False)
stop_aru()

db = sqlite3.connect(os.path.join(DATA, "aru.db"))
db.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('notch.over_fullscreen', '1')")
db.commit()
db.close()
start_aru()
over("on-window", window(), True)
over("on-topmost-window", window("topmost"), True)
if os.path.exists(EDGE):
    over("on-browser", browser, True)
stop_aru()
sys.exit(0 if all(results) else 1)
