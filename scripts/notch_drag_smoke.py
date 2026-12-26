"""Drag the notch along the top edge on a real Windows desktop (the CI
runner) and check that it moves and stays where it was dropped. Run by
.github/workflows/notch-drag-smoke.yml.

    python scripts/notch_drag_smoke.py <path to aru.exe>

Two ways in, both as a person would do it with a mouse:
  1. press on the pill straight away and drag it (the board never opens);
  2. hover until the board opens, then drag it by its header bar.

Then it pins the board open, leaves it, comes back and unpins it.
"""

import ctypes
import os
import sqlite3
import subprocess
import sys
import time
from ctypes import wintypes

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SetProcessDPIAware()

ARU = sys.argv[1]
DATA = os.path.join(os.environ["APPDATA"], "dev.aru.app")
W, H = user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)
print(f"screen {W}x{H}")

ULONG_PTR = ctypes.c_size_t


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]


class _U(ctypes.Union):
    _fields_ = [("mi", MOUSEINPUT), ("pad", ctypes.c_byte * 32)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("u", _U)]


def _send(i):
    arr = (INPUT * 1)(i)
    user32.SendInput(1, arr, ctypes.sizeof(INPUT))


def move(x, y):
    i = INPUT(type=0)
    i.u.mi = MOUSEINPUT(int(x * 65535 / (W - 1)), int(y * 65535 / (H - 1)), 0, 0x0001 | 0x8000, 0, 0)
    _send(i)


def button(down):
    i = INPUT(type=0)
    i.u.mi = MOUSEINPUT(0, 0, 0, 0x0002 if down else 0x0004, 0, 0)
    _send(i)


EnumProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


def notch():
    found = []

    def cb(h, _):
        n = user32.GetWindowTextLengthW(h)
        b = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(h, b, n + 1)
        if b.value == "Aru notch" and user32.IsWindowVisible(h):
            found.append(h)
        return True

    user32.EnumWindows(EnumProc(cb), 0)
    return found[0] if found else None


def rect(h):
    r = wintypes.RECT()
    user32.GetWindowRect(h, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def setting(key):
    db = sqlite3.connect(os.path.join(DATA, "aru.db"))
    try:
        row = db.execute("SELECT value FROM settings WHERE key = ?", (key,)).fetchone()
        return row[0] if row else None
    finally:
        db.close()


results = []


def check(name, ok, detail=""):
    results.append(ok)
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)


def drag_to(x0, y, dx, settle):
    """Press at (x0, y) after `settle` seconds of hovering, then carry it."""
    move(x0 - 200, y + 200)  # start well away, like a real approach
    time.sleep(0.6)
    move(x0, y)
    time.sleep(settle)
    button(True)
    time.sleep(0.05)
    steps = 30
    for s in range(1, steps + 1):
        move(x0 + dx * s / steps, y)
        time.sleep(0.02)
    time.sleep(0.2)
    button(False)
    time.sleep(1.0)
    move(x0 + dx, y + 400)  # leave it
    time.sleep(1.0)


aru = subprocess.Popen([ARU, "--background"])
h = None
for _ in range(90):
    h = notch()
    if h:
        break
    time.sleep(1)
if not h:
    print("::error::the notch window never showed")
    log = os.path.join(DATA, "aru.log")
    if os.path.exists(log):
        print(open(log, encoding="utf-8", errors="replace").read()[-4000:])
    sys.exit(1)
time.sleep(6)

# 1. Press on the pill before the board opens and drag it 250 px right.
l, t, r, b = rect(h)
cx = (l + r) // 2
print("notch before", (l, t, r, b), "pill centre", cx, "notch.x", setting("notch.x"))
drag_to(cx, t + 14, 250, 0.12)
l2, t2, r2, b2 = rect(h)
moved = (l2 + r2) // 2 - cx
check("pill drag moves the notch", abs(moved - 250) <= 40, f"moved {moved} px, notch.x={setting('notch.x')}")

# 2. Hover until the board opens, then drag it back by the header bar.
cx = (l2 + r2) // 2
drag_to(cx, t2 + 20, -250, 1.2)
l3, t3, r3, b3 = rect(h)
moved = (l3 + r3) // 2 - cx
check("board-header drag moves the notch", abs(moved + 250) <= 60, f"moved {moved} px, notch.x={setting('notch.x')}")

# 3. It stays there after a restart.
saved = setting("notch.x")
aru.kill()
aru.wait()
subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
time.sleep(3)
aru = subprocess.Popen([ARU, "--background"])
for _ in range(60):
    h = notch()
    if h:
        break
    time.sleep(1)
time.sleep(4)
l4, t4, r4, b4 = rect(h) if h else (0, 0, 0, 0)
check("dropped spot survives a restart", h is not None and abs((l4 + r4) // 2 - (l3 + r3) // 2) <= 4, f"notch.x={saved}, centre {(l4 + r4) // 2} vs {(l3 + r3) // 2}")

# 4. After sitting untouched long enough for the idle memory trim (30 s),
#    which is how a real PC usually finds it.
if h:
    time.sleep(50)
    l, t, r, b = rect(h)
    cx = (l + r) // 2
    drag_to(cx, t + 14, 250, 0.12)
    l5, t5, r5, b5 = rect(h)
    moved = (l5 + r5) // 2 - cx
    check("pill drag after 50 s idle", abs(moved - 250) <= 40, f"moved {moved} px, notch.x={setting('notch.x')}")
    time.sleep(50)
    cx = (l5 + r5) // 2
    drag_to(cx, t5 + 20, -250, 1.2)
    l6, t6, r6, b6 = rect(h)
    moved = (l6 + r6) // 2 - cx
    check("board-header drag after 50 s idle", abs(moved + 250) <= 60, f"moved {moved} px")

# 5. Another always-on-top app (like Numa) started after Aru, with a
#    transparent window over the top strip that keeps raising itself.
if h:
    here = os.path.dirname(os.path.abspath(__file__))
    cover = subprocess.Popen([sys.executable, os.path.join(here, "topmost_cover.py")])
    time.sleep(4)
    l, t, r, b = rect(h)
    cx = (l + r) // 2
    drag_to(cx, t + 14, 250, 0.12)
    l7, t7, r7, b7 = rect(h)
    moved = (l7 + r7) // 2 - cx
    check("pill drag under another always-on-top app", abs(moved - 250) <= 40, f"moved {moved} px")
    cx = (l7 + r7) // 2
    drag_to(cx, t7 + 20, -250, 1.2)
    l8, t8, r8, b8 = rect(h)
    moved = (l8 + r8) // 2 - cx
    check("board-header drag under another always-on-top app", abs(moved + 250) <= 60, f"moved {moved} px")
    cover.kill()

# 6. A pinned board still takes clicks after the pointer has been away. Up to
#    0.3.37 only the pill's own spot did, so it couldn't be unpinned.
if h:
    l, t, r, b = rect(h)
    drag_to((l + r) // 2, t + 14, 200 - (l + r) // 2, 0.12)  # room for the whole board
    l, t, r, b = rect(h)
    cx, z = (l + r) // 2, (r - l) / 1480
    pin = (cx + int(641 * z), t + int(58 * z))  # Notch.tsx: SHIFT + half the board - 59, STRIP + 22

    def press(x, y):
        for s in range(1, 11):  # from the pill, as a hand would
            move(cx + (x - cx) * s / 10, t + 14 + (y - t - 14) * s / 10)
            time.sleep(0.02)
        time.sleep(0.3)
        button(True)
        time.sleep(0.05)
        button(False)
        time.sleep(1.0)

    move(cx, t + 14)
    time.sleep(1.5)
    press(*pin)
    check("the pin button pins the board", setting("notch.pinned") == "1", f"pill at {cx}, pin at {pin}, notch.pinned={setting('notch.pinned')}")
    move(cx, H - 100)
    time.sleep(2)
    # Straight to the button from below: not over the pill on the way.
    move(pin[0], H - 100)
    time.sleep(0.3)
    move(*pin)
    time.sleep(0.8)
    button(True)
    time.sleep(0.05)
    button(False)
    time.sleep(1.0)
    check("it unpins after the pointer has been away", setting("notch.pinned") == "0", f"notch.pinned={setting('notch.pinned')}")

log = os.path.join(DATA, "aru.log")
if os.path.exists(log):
    print("---- aru.log (tail)")
    print(open(log, encoding="utf-8", errors="replace").read()[-2500:])
aru.kill()
subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
sys.exit(0 if all(results) else 1)
