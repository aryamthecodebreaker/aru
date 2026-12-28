"""Try the notch with two real screens on a Windows desktop (the CI runner,
with a virtual second screen). Run by .github/workflows/two-screens-smoke.yml.

    python scripts/two_screens_smoke.py <aru.exe> <deviceinstaller64.exe>

Checks: it starts on the main screen, a drag carries it to the second one,
unplugging that screen brings it back and plugging it in returns it,
"mouse" makes it follow the pointer, another scale keeps its size right,
it's hidden from a screen grab only when asked, and the board still opens.
The pointer jump works with two screens and lets go of its keys with one.
"""

import ctypes
import os
import sqlite3
import subprocess
import sys
import time
from ctypes import wintypes

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32")
shcore = ctypes.WinDLL("shcore")
# Per-monitor aware: real pixels on every screen.
user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))

ARU, VDD = sys.argv[1], os.path.abspath(sys.argv[2])
DATA = os.path.join(os.environ["APPDATA"], "dev.aru.app")
DB = os.path.join(DATA, "aru.db")
PILL, WIN = 240, 1480
results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)


# ---------------------------------------------------------------- screens

MonProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HMONITOR, wintypes.HDC, ctypes.POINTER(wintypes.RECT), wintypes.LPARAM)


class MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wintypes.DWORD), ("rcMonitor", wintypes.RECT), ("rcWork", wintypes.RECT), ("dwFlags", wintypes.DWORD)]


def screens():
    """[(left, top, width, height, scale, is_main)], the main one first."""
    out = []

    def cb(m, _dc, _r, _l):
        i = MONITORINFO(cbSize=ctypes.sizeof(MONITORINFO))
        user32.GetMonitorInfoW(m, ctypes.byref(i))
        dx, dy = wintypes.UINT(), wintypes.UINT()
        shcore.GetDpiForMonitor(m, 0, ctypes.byref(dx), ctypes.byref(dy))
        r = i.rcMonitor
        out.append((r.left, r.top, r.right - r.left, r.bottom - r.top, dx.value / 96, bool(i.dwFlags & 1)))
        return True

    user32.EnumDisplayMonitors(None, None, MonProc(cb), 0)
    return sorted(out, key=lambda s: not s[5])


def plug(on):
    # The installer reads its files from its own folder.
    subprocess.run([VDD, "enableidd", "1" if on else "0"], cwd=os.path.dirname(VDD), timeout=60)
    want = 2 if on else 1
    if not wait(lambda: len(screens()) == want, 20) and on:
        user32.SetDisplayConfig(0, None, 0, None, 0x80 | 0x4)  # apply, extend
        wait(lambda: len(screens()) == want, 20)
    time.sleep(1)
    print("screens now", screens(), flush=True)
    return len(screens()) == want


def wait(f, secs):
    end = time.time() + secs
    while time.time() < end:
        if f():
            return True
        time.sleep(0.2)
    return False


# ------------------------------------------------------------------ mouse

ULONG_PTR = ctypes.c_size_t


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("mi", MOUSEINPUT)]


def _mouse(x, y, flags):
    i = INPUT(type=0, mi=MOUSEINPUT(int(x), int(y), 0, flags, 0, 0))
    user32.SendInput(1, ctypes.byref(i), ctypes.sizeof(INPUT))


def move(x, y):
    # Absolute over the whole desktop, all screens (0x4000 | 0x8000 | 0x1).
    vx, vy, vw, vh = (user32.GetSystemMetrics(k) for k in (76, 77, 78, 79))
    _mouse((x - vx) * 65535 / (vw - 1), (y - vy) * 65535 / (vh - 1), 0xC001)


def button(down):
    _mouse(0, 0, 0x2 if down else 0x4)


# ------------------------------------------------------------------ notch

EnumProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


def notch():
    found = []

    def cb(h, _):
        b = ctypes.create_unicode_buffer(64)
        user32.GetWindowTextW(h, b, 64)
        if b.value == "Aru notch" and user32.IsWindowVisible(h):
            found.append(h)
        return True

    user32.EnumWindows(EnumProc(cb), 0)
    return found[0] if found else None


def rect(h):
    r = wintypes.RECT()
    user32.GetWindowRect(h, ctypes.byref(r))
    return r.left, r.top, r.right - r.left, r.bottom - r.top


def pill(h):
    """Centre of the pill, just under the top edge."""
    x, y, w, _ = rect(h)
    return x + w // 2, y + 14


def hangs_on(h, s):
    """At the top of screen `s`, its size right for that screen's scale."""
    x, y, w, _ = rect(h)
    c = x + w // 2
    half = PILL * s[4] / 2
    return y == s[1] and s[0] + half - 2 <= c <= s[0] + s[2] - half + 2 and abs(w - WIN * s[4]) <= 3


def setting(key):
    with sqlite3.connect(DB) as db:
        row = db.execute("SELECT value FROM settings WHERE key = ?", (key,)).fetchone()
    return row[0] if row else None


def put(key, value):
    # The hover loop reads the screen setting every second.
    with sqlite3.connect(DB, timeout=10) as db:
        db.execute("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value", (key, value))


def grab(h):
    """The pixels where the pill is, as a screen recorder would get them."""
    x, y = pill(h)
    w, ht = 200, 24
    x, y = x - w // 2, y - 12
    user32.GetDC.restype = gdi32.CreateCompatibleDC.restype = gdi32.CreateCompatibleBitmap.restype = ctypes.c_void_p
    for f in (gdi32.CreateCompatibleDC, gdi32.DeleteDC, gdi32.DeleteObject):
        f.argtypes = [ctypes.c_void_p]
    gdi32.CreateCompatibleBitmap.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
    gdi32.SelectObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    gdi32.BitBlt.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_void_p, ctypes.c_int, ctypes.c_int, wintypes.DWORD]
    gdi32.GetPixel.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
    gdi32.GetPixel.restype = wintypes.DWORD
    user32.ReleaseDC.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    src = user32.GetDC(None)
    dc = gdi32.CreateCompatibleDC(src)
    bmp = gdi32.CreateCompatibleBitmap(src, w, ht)
    gdi32.SelectObject(dc, bmp)
    gdi32.BitBlt(dc, 0, 0, w, ht, src, x, y, 0x40CC0020)  # SRCCOPY | CAPTUREBLT
    px = [gdi32.GetPixel(dc, i, j) for j in range(2, ht, 4) for i in range(2, w, 4)]
    gdi32.DeleteDC(dc)
    gdi32.DeleteObject(bmp)
    user32.ReleaseDC(None, src)
    # Share of near-black pixels: the pill's body.
    return sum(1 for p in px if max(p & 255, p >> 8 & 255, p >> 16 & 255) < 40) / len(px)


def affinity(h):
    a = wintypes.DWORD()
    user32.GetWindowDisplayAffinity(h, ctypes.byref(a))
    return a.value


def jump_keys_free():
    """Can another program have Win+Alt+J?"""
    ok = bool(user32.RegisterHotKey(None, 1, 0x0001 | 0x0008, ord("J")))
    user32.UnregisterHotKey(None, 1)
    return ok


def jump_map():
    """The pointer jump's map, if it's open."""
    found = []

    def cb(h, _):
        b = ctypes.create_unicode_buffer(64)
        user32.GetWindowTextW(h, b, 64)
        if b.value == "Aru overlay" and user32.IsWindowVisible(h):
            found.append(h)
        return True

    user32.EnumWindows(EnumProc(cb), 0)
    return bool(found)


def press_jump():
    for vk in (0x5B, 0x12, ord("J")):
        user32.keybd_event(vk, 0, 0, 0)
        time.sleep(0.03)
    for vk in (ord("J"), 0x12, 0x5B):
        user32.keybd_event(vk, 0, 2, 0)
        time.sleep(0.03)


def start():
    global proc
    proc = subprocess.Popen([ARU, "--background"])
    if not wait(notch, 90):
        print("::error::the notch window never showed")
        finish()
    time.sleep(5)
    return notch()


def stop():
    proc.kill()
    proc.wait()
    time.sleep(1)


def finish():
    log = os.path.join(DATA, "aru.log")
    if os.path.exists(log):
        print("---- aru.log\n" + open(log, encoding="utf-8", errors="replace").read()[-5000:])
    if proc.poll() is None:
        proc.kill()
    sys.exit(0 if results and all(results) else 1)


# ------------------------------------------------------------------ the run

if not plug(True):
    print("::error::no second screen on this machine")
    sys.exit(1)
user32.SetCursorPos(400, 500)
h = start()
main, second = screens()
check("starts on the main screen", hangs_on(h, main), f"{rect(h)} on {main}")

# The pointer jump: with two screens its keys open the map, and a click on
# the map sends the pointer to that spot. The map keeps the spot the pointer
# was at under it, so a little to the side is much further on the screen.
move(main[0] + main[2] // 2, main[1] + main[3] // 2)
time.sleep(0.5)
px = main[0] + main[2] // 2
press_jump()
ok = wait(jump_map, 10)
time.sleep(2)
move(px + 40, main[1] + main[3] // 2)
time.sleep(0.2)
button(True)
time.sleep(0.05)
button(False)
time.sleep(0.8)
p = wintypes.POINT()
user32.GetCursorPos(ctypes.byref(p))
check("pointer jump works with two screens", ok and p.x > px + 80 and not jump_map(), f"from {px} to {p.x}, map opened: {ok}")

# Shown in a screen grab unless asked: nothing is hidden by default.
dark = grab(h)
check("visible in a screen grab by default", affinity(h) == 0 and dark > 0.5, f"affinity {affinity(h)}, {dark:.0%} pill")

# Carry the pill to the middle of the second screen.
x, y = pill(h)
move(x - 150, y + 250)
time.sleep(0.6)
move(x, y)
time.sleep(0.12)
button(True)
time.sleep(0.05)
tx, ty = second[0] + second[2] // 2, second[1] + 14
for i in range(1, 41):
    move(x + (tx - x) * i / 40, y + (ty - y) * i / 40)
    time.sleep(0.02)
time.sleep(0.3)
button(False)
time.sleep(1.5)
move(tx, ty + 450)
time.sleep(1.5)
check("dragged to the second screen", hangs_on(h, second) and abs(pill(h)[0] - tx) < 60, f"{rect(h)} on {second}, pill at {pill(h)[0]}, wanted {tx}")
chosen = setting("notch.screen")
check("the second screen is remembered", chosen and chosen.startswith("\\\\?\\DISPLAY#"), f"{chosen} / {setting('notch.screen.name')}")

# The board opens there: rest on the pill, the visible area grows.
move(*pill(h))
time.sleep(1.5)
bx, by = pill(h)
move(bx + 40, by + 200)
time.sleep(1)
hit = user32.WindowFromPoint(wintypes.POINT(int(bx + 40), int(by + 200)))
check("the board opens on the second screen", user32.GetAncestor(hit, 2) == h, f"window under the pointer {hit}, notch {h}")
move(bx, by + 700)
time.sleep(1.5)

# Unplug it with the pointer jump's map open on the main screen, then plug it
# back in.
move(main[0] + main[2] // 2, main[1] + main[3] // 2)
time.sleep(0.5)
press_jump()
opened = wait(jump_map, 10)
if plug(False):
    check("unplugged: an open jump map closes", opened and wait(lambda: not jump_map(), 15), f"map opened: {opened}")
    ok = wait(lambda: hangs_on(h, screens()[0]), 8)
    check("unplugged: back on the main screen", ok, f"{rect(h)}")
    check("unplugged: the choice is kept", setting("notch.screen") == chosen)
    check("unplugged: the pointer jump lets go of its keys", wait(jump_keys_free, 15))
    plug(True)
    ok = wait(lambda: len(screens()) == 2 and hangs_on(h, screens()[1]), 8)
    check("plugged in: back on the second screen", ok, f"{rect(h)} on {screens()}")
    check("plugged in: the pointer jump has its keys again", wait(lambda: not jump_keys_free(), 15))
else:
    check("the second screen unplugs", False)
main, second = screens()

# Follow the mouse.
put("notch.screen", "mouse")
move(main[0] + 300, main[1] + 500)
check("follows the mouse to the main screen", wait(lambda: hangs_on(h, main), 5), f"{rect(h)}")
move(second[0] + 300, second[1] + 500)
check("follows the mouse to the second screen", wait(lambda: hangs_on(h, second), 5), f"{rect(h)}")

# Another scale on the second screen (the same call Windows' Settings makes).
# Pinned to it: Windows may move the pointer when it rearranges screens.
put("notch.screen", chosen)
wait(lambda: hangs_on(h, second), 5)
bigger = subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "set_scale.py"), str(second[0]), str(second[1]), "1"], timeout=60).returncode == 0
if bigger and wait(lambda: screens()[1][4] != second[4], 10):
    main, second = screens()
    print("scaled", screens())
    check("right size after a scale change", wait(lambda: hangs_on(h, second), 8), f"{rect(h)} on {second}")
    p = wintypes.POINT()
    user32.GetCursorPos(ctypes.byref(p))
    print("pointer after the scale change", (p.x, p.y))
    put("notch.screen", "mouse")
    move(main[0] + 300, main[1] + 500)
    check("right size going to the other scale", wait(lambda: hangs_on(h, main), 6), f"{rect(h)} on {main}")
    move(second[0] + 300, second[1] + 500)
    check("right size coming back", wait(lambda: hangs_on(h, second), 6), f"{rect(h)} on {second}")
    time.sleep(3)
    check("and it stays put", hangs_on(h, second), f"{rect(h)}")
    move(*pill(h))
    time.sleep(1.5)
    bx, by = pill(h)
    move(bx + 40, by + 200)
    time.sleep(1)
    hit = user32.WindowFromPoint(wintypes.POINT(int(bx + 40), int(by + 200)))
    check("the board opens at that scale", user32.GetAncestor(hit, 2) == h)
    move(second[0] + 300, second[1] + second[3] - 60)
    time.sleep(1.5)
else:
    print("NOTE  this machine wouldn't change the second screen's scale")

# Asked to hide: gone from a screen grab, still on screen.
stop()
put("share.hide", "1")
put("notch.screen", "")
h = start()
dark = grab(h)
check("hidden from a screen grab when asked", affinity(h) == 0x11 and dark < 0.5 and user32.IsWindowVisible(h), f"affinity {affinity(h):#x}, {dark:.0%} pill")
finish()
